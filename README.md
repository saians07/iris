# IRIS

![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)

A private database communication layer written in Rust. Supports PostgreSQL and SQLite.

## Overview

IRIS is a Rust library that provides a typed, async database interface built on `sqlx` and `sea-query`. It handles environment-based configuration, connection pooling, database migrations, and query building — all without needing a live database at compile time.

## Features

- PostgreSQL and SQLite backends via a single `Iris` entry point
- Environment-variable-driven configuration (no hardcoded credentials)
- Built-in migration runner
- Type-safe query building via `sea-query` (no `DATABASE_URL` required at compile time)
- Structured error handling via [`argus`](https://github.com/saians07/argus)
- Tracing support via `argus` logging macros

## Requirements

- Rust 2024 edition
- A running PostgreSQL or SQLite instance
- Environment variables set (see below)

## Environment Variables

Create a `.env` file at the project root.

**PostgreSQL:**

| Variable            | Description                            |
|---------------------|----------------------------------------|
| `database_username` | Database username                      |
| `database_password` | Database password                      |
| `database_name`     | Target database name                   |
| `database_host`     | Database host (e.g. `localhost`)       |
| `database_port`     | Database port (e.g. `5432`)            |
| `database_backend`  | Set to `Postgres`                      |
| `database_ssl_mode` | Optional: `disable`, `allow`, `prefer`, `require`, `verify-ca`, `verify-full`. Default: `verify-full` for any non-loopback host, `prefer` only for `localhost`/`127.0.0.1`/`::1`/unix socket |
| `database_ssl_root_cert` | Optional: path to the CA certificate used to verify the server (`verify-ca`/`verify-full`) |

**SQLite:**

| Variable           | Description                             |
|--------------------|-----------------------------------------|
| `sqlite_path`      | Path to the `.db` file                  |
| `database_backend` | Set to `SQLite`                         |


### Fitur `auth`

Penyimpanan untuk `argus::auth` (`user_repository()`, `token_store()`, `mfa_store()`, `rate_limiter()`) hanya ada bila fitur `auth` dinyalakan. Aplikasi yang hanya butuh database tidak ikut mengompilasi Argon2, OIDC, dan WebAuthn.

```toml
iris = { path = "path/to/iris", features = ["auth"] }
```

`Users` dan migrasi tidak bergantung pada fitur ini: tabel auth selalu dibuat, dan `offboard`/`delete` selalu mencabut sesi serta menghapus faktor MFA.

Tes Iris yang lengkap: `DATABASE_URL=postgres://... cargo test --features auth`. Aturan penyimpanan yang berlaku untuk semua database diuji oleh `argus::auth::testing`, lihat `src/contract_tests.rs`.

### MFA dan offboarding untuk `argus::auth`

`iris.mfa_store()` menyimpan faktor TOTP, passkey, dan kode pemulihan di tabel `user_mfa_factors`, untuk `MfaConfig::new`. Isi kolom `data` dikelola Argus.

Untuk orang yang keluar, panggil `ArgusAuth::offboard_user`. Jangan pakai `users.delete`: email dan identitas SSO-nya bisa didaftarkan lagi. Tutorial lengkap ada di README Argus, bagian "Kewajiban Aplikasi Pemakai".

### Rate limiter untuk `argus::auth`

`iris.rate_limiter()` menyimpan hitungan login dan email di tabel `auth_rate_limits`, sehingga berlaku untuk semua instance. Jalankan `rate_limiter().purge_expired()` dan `token_store().purge_expired()` berkala (cron).

`user_repository().purge_unverified(older_than)` menghapus (soft delete) akun aktif yang emailnya tidak pernah diverifikasi dan tidak punya sesi, minimal berumur 1 hari. Jadwalkan juga, tetapi hanya bila aplikasi memakai `require_verified_email`: tanpa itu, akun yang dipakai tanpa verifikasi ikut terhapus.

## Tracing

IRIS uses [`argus`](https://github.com/saians07/argus) for structured logging. Initialize the tracer at the start of your binary:

```rust
use argus::logs::log;

fn main() {
    log::start_tracing("iris=info");
    // or for more detail:
    // log::start_tracing("iris=debug");
}
```

The directive string is a per-crate level filter — `iris=info` captures informational logs from this crate, `iris=debug` includes debug-level output as well.

Available logging macros from `argus`:

| Macro                   | Description                         |
|-------------------------|-------------------------------------|
| `log_info!`             | Informational message               |
| `log_warn!`             | Warning message                     |
| `log_debug!`            | Debug message                       |
| `log_error!`            | Error message                       |
| `log_info_with_ids!`    | Info with a request ID prefix       |
| `log_warning_with_ids!` | Warning with a request ID prefix    |
| `log_debug_with_ids!`   | Debug with a request ID prefix      |
| `log_error_with_ids!`   | Error with a request ID prefix      |

The `*_with_ids!` variants take a request ID as the first argument and prefix the log line with its first 8 characters.

## Running Migrations

```bash
cargo run --bin migrate
```

Reads `database_backend` from the environment, connects to the configured database, and runs all pending migrations from `./migrations_postgres` or `./migrations_sqlite`. Safe to run repeatedly — only unapplied migrations are executed.

## Usage

### Connect & Migrate

```rust
use argus::logs::log::start_tracing;
use iris::{Iris, core::enums::Backend};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    start_tracing("iris=info");

    let iris = Iris::connect(Backend::Postgres).await?;
    iris.run_migrations().await?;

    Ok(())
}
```

### Users

```rust
use iris::{
    Iris,
    core::enums::Backend,
    domain::dtos::users::{CreateUser, UpdateUser},
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let iris = Iris::connect(Backend::Postgres).await?;
    let users = iris.users().await;

    // Create
    let user = users.create(CreateUser {
        email: "budi@example.com".to_string(),
        fullname: "Budi Santoso".to_string(),
        password_hash: "$argon2id$...".to_string(),
    }, None).await?; // Option<i64>: id of the acting user, for the audit log

    // Find by ID
    if let Some(u) = users.find_by_id(user.id).await? {
        println!("{} <{}>", u.fullname, u.email);
    }

    // Find by email
    if let Some(u) = users.find_by_email("budi@example.com").await? {
        println!("Active: {}", u.is_active);
    }

    // Update
    users.update(user.id, UpdateUser {
        fullname: Some("Budi Santoso Wijaya".to_string()),
        is_active: None,
    }, None).await?;

    // Soft delete: sesi dicabut, email bisa didaftarkan lagi (untuk memblokir: is_active = false)
    users.delete(user.id, None).await?;

    Ok(())
}
```

A runnable version of this example is available at [`examples/users.rs`](examples/users.rs):

```bash
cargo run --example users
```

## Dependencies

| Crate           | Purpose                                        |
|-----------------|------------------------------------------------|
| `sqlx`          | Async database driver & migrations             |
| `sea-query`     | Type-safe SQL query builder (Postgres & SQLite)|
| `sea-query-sqlx`| Bridge between sea-query and sqlx              |
| `tokio`         | Async runtime                                  |
| `dotenvy`       | `.env` file loading                            |
| `jiff`, `jiff-sqlx` | Timestamps; entity fields are `jiff_sqlx::Timestamp`, call `.to_jiff()` for `jiff::Timestamp` |
| `time`          | Internal only: binds timestamps through sea-query, which has no jiff 1.x support yet |
| `uuid`          | UUID support                                   |
| `argus`         | Structured logging & error types               |

## License

This project is licensed under the [MIT License](LICENSE).
