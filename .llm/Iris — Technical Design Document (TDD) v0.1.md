# Iris — Technical Design Document (TDD) v0.1

Dec 12, 2026 · @Suberlin Sinaga

---

## 1. Tujuan Dokumen

Dokumen ini merinci keputusan teknis Iris: arsitektur, stack, skema data, desain komponen, alur data, penanganan error, konfigurasi, migrasi, dan pengujian. Dokumen ini adalah acuan implementasi dan diturunkan dari PRD Iris v0.1.

---

## 2. Stack Teknologi

| Komponen | Library | Versi | Alasan |
|---|---|---|---|
| Bahasa | Rust | edition 2024 | Keamanan memori, performa, async native |
| Runtime async | `tokio` | 1.54 | Multi-thread runtime; `macros` + `rt-multi-thread` |
| Driver database | `sqlx` | 0.9 | Async-native, connection pool, migrasi berbasis file SQL |
| TLS | `rustls` (via sqlx) | — | TLS tanpa dependensi OpenSSL |
| Query builder | `sea-query` | 1.0 | Type-safe SQL, satu kode untuk Postgres dan SQLite |
| Bridge sqlx ↔ sea-query | `sea-query-sqlx` | 0.9 | Mengonversi query sea-query ke argumen sqlx |
| Error & logging | `argus` | 0.1 (git) | Dipakai konsisten di seluruh ekosistem; menyediakan `ArgusErr` dan tracing |
| Env loading | `dotenvy` | 0.15 | Memuat `.env` ke environment proses |
| Timestamps | `chrono` | 0.4 | Tipe `DateTime<Utc>` untuk mapping kolom `TIMESTAMPTZ` |
| UUID | `uuid` | 1.29 | Tersedia bila dibutuhkan; saat ini ID memakai `BIGINT IDENTITY` |

---

## 3. Arsitektur Komponen

```
┌─────────────────────────────────┐
│         Aplikasi Pemanggil      │
└────────────────┬────────────────┘
                 │ memanggil fungsi
                 ▼
┌─────────────────────────────────┐
│        pub struct Iris          │  ← entry point publik
│  connect(Backend) → Iris        │
│  run_migrations()               │
└────────────────┬────────────────┘
                 │ memegang
                 ▼
┌─────────────────────────────────┐
│      core::database::Pool       │  ← internal, tidak diekspos
│  Pool::Postgres(PgPool)         │
│  Pool::SQLite(SqlitePool)       │
│                                 │
│  fetch_optional / fetch_one /   │
│  fetch_all / execute / begin    │
└────────────────┬────────────────┘
                 │ dipakai oleh
                 ▼
┌─────────────────────────────────┐
│   domain::entities::Users<'a>  │  ← aksesor domain
│  find_by_id / find_by_email    │
│  create / update / delete      │
└─────────────────────────────────┘
```

**Aturan visibilitas:**
- `Pool` dan `Tx` adalah `pub(crate)` — tidak bisa diakses dari luar crate.
- `Users` adalah publik, tapi `pool` di dalamnya adalah `pub(crate)`.
- Aplikasi pemanggil hanya bisa menyentuh `Iris`, `Users`, DTO, dan enum `Backend`.

---

## 4. Desain Komponen

### 4.1 `Iris` (lib.rs)

Struct publik yang menjadi satu-satunya titik masuk SDK. Memegang `Pool` secara privat.

**Koneksi** membaca variabel lingkungan dengan makro `env!` internal, lalu membangun `PgConnectOptions` atau `SqliteConnectOptions`. Koneksi tidak diekspos keluar.

**Migrasi** dijalankan dari direktori berbeda per backend:
- Postgres → `./migrations_postgres/`
- SQLite → `./migrations_sqlite/`

Tabel riwayat migrasi disimpan di `application._iris_migration` (dikonfigurasi di `sqlx.toml`).

**Aksesor domain** (`users()`) mengembalikan struct aksesor yang meminjam referensi ke `Pool` dengan lifetime yang terikat ke `Iris`. Tidak ada state yang disalin.

### 4.2 `core::database::Pool` dan `Tx`

Abstraksi internal atas dua backend. Keduanya mengimplementasikan operasi yang sama melalui makro `impl_sql_func!`:

| Metode | Keterangan |
|---|---|
| `fetch_optional` | Query yang bisa mengembalikan 0 atau 1 baris |
| `fetch_one` | Query yang wajib mengembalikan tepat 1 baris; error jika tidak ada |
| `fetch_all` | Query yang mengembalikan 0 atau lebih baris |
| `execute` | Query tanpa baris kembalian; mengembalikan jumlah baris yang terpengaruh |
| `begin` | Membuka transaksi baru; mengembalikan `Tx` |

`Tx` mendukung operasi yang sama dengan `Pool`, plus `commit()` dan `rollback()`.

**Cara kerja query:** `sea-query` membangun query sebagai `SelectStatement` / `InsertStatement` / dll. `sea-query-sqlx` mengonversinya ke SQL string dan argumen yang kompatibel dengan sqlx melalui `build_sqlx(PostgresQueryBuilder)` atau `build_sqlx(SqliteQueryBuilder)`.

### 4.3 `core::enums::Backend`

Enum publik dengan dua varian: `Postgres` dan `SQLite`. Mengimplementasikan `FromStr` untuk parsing dari string environment variable `database_backend`.

### 4.4 `core::helper::map_db_error`

Fungsi internal yang mengonversi `sqlx::Error` ke `ArgusErr`. Pemetaan:

| `sqlx::Error` | `ArgusErr` |
|---|---|
| `unique_violation` | Operasi gagal: "Data sudah ada" |
| `RowNotFound` | `ArgusErr::NOTFOUND` |
| `PoolTimedOut`, `PoolClosed`, `Io` | Operasi gagal: "Database tidak tersedia" |
| Lainnya | Operasi gagal: "Database operation gagal." |

### 4.5 `domain::entities::users::User` dan `Users`

`User` adalah struct yang memetakan langsung ke tabel `application.users`. Di-derive `sqlx::FromRow` untuk mapping otomatis dari hasil query. Juga menggunakan makro `#[enum_def]` dari sea-query untuk menghasilkan `UserIden` — enum yang merepresentasikan nama kolom secara type-safe dalam query builder.

`Users<'a>` adalah aksesor yang meminjam `&'a Pool`. Tidak menyimpan state apapun selain referensi tersebut.

### 4.6 `domain::dtos::users`

Dua struct input:

- `CreateUser` — data yang diperlukan untuk membuat user baru: `email`, `fullname`, `password_hash`.
- `UpdateUser` — data yang bisa diperbarui, semua opsional: `fullname`, `is_active`.

---

## 5. Skema Data

### 5.1 Postgres (`migrations_postgres/`)

Semua tabel berada di schema `application`.

**users**

| Kolom | Tipe | Constraint |
|---|---|---|
| `id` | `BIGINT GENERATED ALWAYS AS IDENTITY` | PRIMARY KEY |
| `email` | `TEXT NOT NULL` | Unik via `users_email_lower_key` pada `lower(email)` |
| `fullname` | `TEXT NOT NULL` | |
| `password_hash` | `TEXT NOT NULL` | |
| `is_active` | `BOOLEAN NOT NULL DEFAULT true` | |
| `email_verified_at` | `TIMESTAMPTZ` | Nullable |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable; diisi saat soft delete |

**roles**

| Kolom | Tipe | Constraint |
|---|---|---|
| `id` | `BIGINT GENERATED ALWAYS AS IDENTITY` | PRIMARY KEY |
| `name` | `TEXT NOT NULL` | Unik via `name_lower_key` pada `name` |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable |

**permissions**

| Kolom | Tipe | Constraint |
|---|---|---|
| `id` | `BIGINT GENERATED ALWAYS AS IDENTITY` | PRIMARY KEY |
| `action` | `TEXT NOT NULL` | Unik via `application_action_lower` pada `lower(action)` |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable |

**role_permissions** — junction `roles` ↔ `permissions`

| Kolom | Tipe | Constraint |
|---|---|---|
| `role_id` | `BIGINT` | FK → `roles(id)` ON DELETE CASCADE |
| `permission_id` | `BIGINT` | FK → `permissions(id)` ON DELETE CASCADE |
| `created_at`, `updated_at` | `TIMESTAMPTZ` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable |
| — | — | PRIMARY KEY (`role_id`, `permission_id`) |

**user_roles** — junction `users` ↔ `roles`

| Kolom | Tipe | Constraint |
|---|---|---|
| `user_id` | `BIGINT` | FK → `users(id)` ON DELETE CASCADE |
| `role_id` | `BIGINT` | FK → `roles(id)` ON DELETE CASCADE |
| `created_at`, `updated_at` | `TIMESTAMPTZ` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable |
| — | — | PRIMARY KEY (`user_id`, `role_id`) |

**exchanges**

| Kolom | Tipe | Constraint |
|---|---|---|
| `id` | `BIGINT GENERATED ALWAYS AS IDENTITY` | PRIMARY KEY |
| `name` | `VARCHAR(125) NOT NULL` | |
| `slug` | `VARCHAR(125) NOT NULL` | Unik via `exchange_slug_lower` pada `lower(slug)` |
| `created_at`, `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable |

**currencies**

| Kolom | Tipe | Constraint |
|---|---|---|
| `id` | `BIGINT GENERATED ALWAYS AS IDENTITY` | PRIMARY KEY |
| `name` | `VARCHAR(60) NOT NULL` | |
| `code` | `VARCHAR(9) NOT NULL` | Unik bersama `name` via `currency_code_name_lower` |
| `created_at`, `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable |

**pairs**

| Kolom | Tipe | Constraint |
|---|---|---|
| `id` | `BIGINT GENERATED ALWAYS AS IDENTITY` | PRIMARY KEY |
| `base_id` | `BIGINT` | FK → `currencies(id)` ON DELETE CASCADE |
| `quote_id` | `BIGINT` | FK → `currencies(id)` ON DELETE CASCADE |
| `created_at`, `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable |
| — | — | Unik via `pair_base_and_quote` pada `(base_id, quote_id)` |

**trading_pair_configs**

| Kolom | Tipe | Constraint |
|---|---|---|
| `id` | `BIGINT GENERATED ALWAYS AS IDENTITY` | PRIMARY KEY |
| `exchange_id` | `BIGINT` | FK → `exchanges(id)` ON DELETE CASCADE |
| `pair_id` | `BIGINT` | FK → `pairs(id)` ON DELETE CASCADE |
| `max_amount` | `NUMERIC(36,18) NOT NULL DEFAULT 0` | |
| `max_drawdown` | `DOUBLE PRECISION NOT NULL DEFAULT 0.05` | |
| `daily_lost_overall` | `DOUBLE PRECISION NOT NULL DEFAULT 0.02` | |
| `max_order` | `NUMERIC(36,18) NOT NULL DEFAULT 0` | |
| `precision` | `BIGINT NOT NULL DEFAULT 1` | |
| `created_at`, `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable |

**balances**

| Kolom | Tipe | Constraint |
|---|---|---|
| `currency_id` | `BIGINT` | PK + FK → `currencies(id)` ON DELETE CASCADE |
| `total` | `NUMERIC(36,18) NOT NULL DEFAULT 0` | |
| `available` | `NUMERIC(36,18) NOT NULL DEFAULT 0` | |
| `frozen` | `NUMERIC(36,18) NOT NULL DEFAULT 0` | |
| `reserved` | `NUMERIC(36,18) NOT NULL DEFAULT 0` | |
| `created_at`, `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | |
| `deleted_at` | `TIMESTAMPTZ` | Nullable |

**audit_logs**

| Kolom | Tipe | Constraint |
|---|---|---|
| `id` | `BIGINT GENERATED ALWAYS AS IDENTITY` | PRIMARY KEY |
| `event` | `VARCHAR(526) NOT NULL` | Contoh: `user.create`, `user.delete` |
| `ref_id` | `BIGINT NOT NULL` | ID entitas yang terdampak |
| `actor_id` | `BIGINT` | FK → `users(id)`; nullable (sistem bisa menjadi aktor) |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` | Append-only; tidak ada `updated_at` |

### 5.2 SQLite (`migrations_sqlite/`)

Tabel `users` dengan penyesuaian tipe:

| Perbedaan dari Postgres | Keterangan |
|---|---|
| `id INTEGER PRIMARY KEY AUTOINCREMENT` | SQLite tidak mendukung `BIGINT GENERATED ALWAYS AS IDENTITY` |
| Timestamp sebagai `TEXT` dengan format ISO 8601 | SQLite tidak punya tipe `TIMESTAMPTZ` native |
| `is_active INTEGER CHECK (is_active IN (0, 1))` | SQLite tidak punya tipe `BOOLEAN` native |

---

## 6. Desain API (Signature Publik)

```
Iris::connect(backend: Backend) -> Result<Iris, ArgusErr>
Iris::run_migrations(&self) -> Result<(), ArgusErr>
Iris::users(&self) -> Users<'_>

Users::find_by_id(&self, id: i64) -> Result<Option<User>, ArgusErr>
Users::find_by_email(&self, email: &str) -> Result<Option<User>, ArgusErr>
Users::create(&self, data: CreateUser, actor: i64) -> Result<User, ArgusErr>
Users::update(&self, id: i64, data: UpdateUser, actor: i64) -> Result<User, ArgusErr>
Users::delete(&self, id: i64, actor: i64) -> Result<User, ArgusErr>
```

Semua operasi tulis (`create`, `update`, `delete`) menerima `actor: i64` — ID user yang melakukan tindakan — untuk keperluan audit log.

---

## 7. Alur Data

### 7.1 Create User

1. Aplikasi memanggil `users.create(data, actor)`.
2. Iris membuka transaksi (`pool.begin()`).
3. Iris menjalankan `INSERT INTO users ... RETURNING *` via sea-query.
4. Iris menjalankan `INSERT INTO audit_logs` dengan event `user.create`, `ref_id` = ID user baru, `actor_id` = actor.
5. Iris memanggil `tx.commit()`.
6. Iris mengembalikan `User` yang baru dibuat.

Jika email sudah ada, `sqlx` mengembalikan `unique_violation` → `map_db_error` mengonversinya ke `ArgusErr::operation("Data sudah ada", ...)`.

### 7.2 Update User

1. Aplikasi memanggil `users.update(id, data, actor)`.
2. Iris membangun `UPDATE users SET ... WHERE id = $id AND deleted_at IS NULL RETURNING *`.
3. Field yang `None` di `UpdateUser` tidak dimasukkan ke query (partial update eksplisit).
4. Iris menjalankan query update dan audit log dalam satu transaksi.
5. Iris mengembalikan `User` yang sudah diperbarui.

Jika user tidak ditemukan, `fetch_one` mengembalikan `sqlx::Error::RowNotFound` → `ArgusErr::NOTFOUND`.

### 7.3 Delete User (Soft Delete)

1. Aplikasi memanggil `users.delete(id, actor)`.
2. Iris membangun `UPDATE users SET deleted_at = now() WHERE id = $id AND deleted_at IS NULL RETURNING *`.
3. `fetch_optional` digunakan; jika hasil `None`, dikembalikan `ArgusErr::NOTFOUND`.
4. Audit log ditulis dalam transaksi yang sama.
5. Iris mengembalikan `User` dengan `deleted_at` yang sudah terisi.

### 7.4 Find

Semua query `find_*` menambahkan kondisi `deleted_at IS NULL` — record yang sudah dihapus (soft delete) tidak muncul.

---

## 8. Strategi Penanganan Error

Semua error dikembalikan sebagai `ArgusErr`. Tidak ada `panic` atau `unwrap` di jalur operasi normal.

| Sumber Error | Konversi |
|---|---|
| Variabel lingkungan tidak ada | `ArgusErr::operation("Failed to fetch connection data!", e)` |
| Port bukan angka | `ArgusErr::operation("Database port harus angka.", e)` |
| Koneksi gagal | `ArgusErr::operation("Failed to connect to db!", e)` |
| Migrasi gagal | `ArgusErr::operation("Failed to migrate the database.", e)` |
| Unique violation | `ArgusErr::operation("Data sudah ada", e)` |
| Row not found | `ArgusErr::NOTFOUND` |
| Pool timeout / closed / IO | `ArgusErr::operation("Database tidak tersedia", e)` |
| Error database lainnya | `ArgusErr::operation("Database operation gagal.", e)` |

---

## 9. Strategi Migrasi Skema

**Format penamaan file:** `YYYYMMDDHHMMSS_<deskripsi>.sql`

**Dua direktori terpisah:**
- `migrations_postgres/` — untuk backend PostgreSQL
- `migrations_sqlite/` — untuk backend SQLite

**Tabel riwayat migrasi:** `application._iris_migration` (dikonfigurasi di `sqlx.toml`).

**Eksekusi:** hanya lewat perintah eksplisit `cargo run --bin migrate`. Tidak pernah otomatis saat `Iris::connect()` dipanggil.

**Aturan:**
- Migrasi bersifat satu arah. Tidak ada down migration.
- Koreksi atas migrasi yang salah dilakukan dengan migrasi baru, bukan mengubah file lama.
- File migrasi yang sudah dijalankan di lingkungan manapun tidak boleh dimodifikasi.

**Membuat file migrasi baru:**
```
sqlx migrate add --source migrations_postgres <nama>
sqlx migrate add --source migrations_sqlite <nama>
```

---

## 10. Konfigurasi Lingkungan

**PostgreSQL:**

| Variabel | Keterangan |
|---|---|
| `database_username` | Username PostgreSQL |
| `database_password` | Password PostgreSQL |
| `database_name` | Nama database |
| `database_host` | Host database |
| `database_port` | Port database (integer) |
| `database_backend` | Nilai: `Postgres` |

**SQLite:**

| Variabel | Keterangan |
|---|---|
| `sqlite_path` | Path ke file `.db` |
| `database_backend` | Nilai: `SQLite` |

Semua variabel dimuat dari `.env` via `dotenvy::dotenv()`. File `.env` tidak boleh di-commit. Pool Postgres dibatasi maksimal 5 koneksi; pool SQLite dibatasi maksimal 1 koneksi.

---

## 11. Observabilitas

Iris menggunakan `argus` untuk tracing. Inisialisasi dilakukan di binary pemanggil:

```
argus::logs::log::start_tracing("iris=info")  // atau "iris=debug"
```

Makro log yang tersedia: `argus::log_info!`, `argus::log_warn!`, `argus::log_debug!`, `argus::log_error!`.

Setiap operasi tulis yang melibatkan transaksi (create, update, delete) mencatat entri di tabel `audit_logs` sebagai bagian dari transaksi yang sama — bukan secara terpisah setelah commit.

---

## 12. Strategi Pengujian

| Jenis | Ketentuan |
|---|---|
| Unit test | Hanya untuk logika murni: parsing, validasi, transformasi yang tidak menyentuh database |
| Integration test | Wajib menggunakan database nyata; mock dilarang karena tidak mendeteksi skema yang tidak sinkron |
| Isolasi test | Setiap integration test berjalan dalam transaksi yang di-rollback setelah selesai, sehingga tidak meninggalkan efek samping |
| Lingkungan test | Database test terpisah dari staging dan produksi; dikonfigurasi via env vars yang berbeda |
| Regression | Setiap bug produksi harus memiliki test yang mereproduksinya sebelum perbaikan dimerge |

---

*Dokumen ini diturunkan dari PRD Iris v0.1 dan merupakan acuan teknis implementasi rilis pertama.*
