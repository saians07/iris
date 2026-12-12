# Iris — Product Requirement Document (PRD) v0.1

Dec 12, 2026 · @Suberlin Sinaga

---

## 1. Latar Belakang & Tujuan Produk

BRD Iris menetapkan bahwa semua aplikasi milik pemilik mengakses data hanya lewat satu pintu, dengan struktur data yang dikelola terpusat, catatan historis yang tidak bisa diubah, dan setiap tindakan yang bisa diaudit. BRD secara eksplisit mendelegasikan pilihan teknologi dan rancangan teknis ke dokumen ini.

PRD ini menetapkan apa yang Iris harus bisa lakukan, siapa yang menggunakannya, bagaimana keberhasilannya diukur, dan apa yang harus dipenuhi sebelum rilis pertama.

---

## 2. Definisi Produk

Iris adalah sebuah **SDK** — bukan layanan jaringan, bukan daemon, bukan API server. Aplikasi menyertakan Iris sebagai dependensi dan menggunakannya langsung di dalam prosesnya sendiri untuk membaca serta menyimpan data.

Iris tidak berjalan sendiri. Tidak ada HTTP, tidak ada port, tidak ada proses terpisah. Akses data terjadi melalui pemanggilan fungsi di dalam proses yang sama.

---

## 3. Keputusan Teknologi

BRD mendelegasikan keputusan ini ke PRD.

| Keputusan | Pilihan | Alasan |
|---|---|---|
| Bahasa | Rust | Keamanan memori, performa, dan ekosistem async yang matang |
| Backend utama | PostgreSQL | Transaksi ACID penuh dan mekanisme durabilitas yang proven |
| Backend sekunder | SQLite | Pengujian lokal dan lingkungan tanpa server database terpisah |
| Skema database | Namespace `application` | Isolasi dari skema bawaan database; semua entitas Iris di bawah satu namespace |

---

## 4. Pengguna & Aktor

| Aktor | Peran terhadap Iris |
|---|---|
| **Aplikasi pemanggil** | Menggunakan Iris untuk menyimpan dan membaca data |
| **Pemilik** | Menjalankan migrasi, backup, dan pemulihan; mengelola konfigurasi dan aturan masa simpan |
| **Argus** | Menerima laporan kesalahan dan jejak akses dari Iris |
| **Kiri** | Menyediakan database, penyimpanan backup, jaringan internal, dan kredensial |

---

## 5. Use Cases

### UC-01 — Aplikasi menyimpan data baru

Aplikasi pemanggil mengirimkan data baru ke Iris. Iris memvalidasi bahwa data tidak duplikat, lalu menyimpannya. Jika data yang sama pernah dikirim sebelumnya (misalnya karena gangguan jaringan), Iris mengembalikan data yang sudah ada tanpa mencatat duplikat.

### UC-02 — Aplikasi membaca data

Aplikasi pemanggil meminta data berdasarkan identitas atau kriteria tertentu. Iris mengembalikan data yang sesuai, atau memberi tahu bahwa data tidak ditemukan.

### UC-03 — Aplikasi memperbarui data

Aplikasi pemanggil memperbarui sebagian atribut data yang ada. Iris memvalidasi bahwa jenis data tersebut boleh diubah (bukan catatan historis) dan bahwa transisi status yang diminta diizinkan sebelum menyimpan perubahan.

### UC-04 — Aplikasi menghapus data

Aplikasi pemanggil meminta penghapusan data. Iris menandai data sebagai terhapus tanpa menghilangkannya secara fisik, selama jenis data tersebut bukan catatan historis.

### UC-05 — Pemilik menjalankan perubahan skema

Pemilik menjalankan perintah migrasi secara eksplisit. Iris menerapkan semua perubahan skema yang belum diterapkan secara berurutan. Migrasi yang sudah diterapkan tidak dijalankan ulang.

### UC-06 — Pemilik memulihkan data

Pemilik menjalankan perintah pemulihan ke titik waktu tertentu. Iris memulihkan data dari backup yang tersedia di penyimpanan Kiri.

### UC-07 — Pemilik mengatur konfigurasi aplikasi

Pemilik menetapkan atau mengubah nilai konfigurasi aplikasi. Iris memvalidasi nilai tersebut terhadap aturan yang berlaku sebelum menyimpannya. Konfigurasi yang melanggar aturan ditolak dengan penjelasan aturan mana yang dilanggar.

### UC-08 — Aplikasi memicu pembersihan data

Aplikasi pemanggil meminta Iris untuk membersihkan data yang sudah melewati masa simpannya. Iris menghapus data yang memenuhi syarat dan mencatat setiap penghapusan di jejak audit.

---

## 6. Persyaratan Fungsional

Setiap persyaratan di bawah dapat ditelusuri ke kebutuhan bisnis di BRD.

### FR-01 — Satu Pintu Akses Data (IR-01)

Iris adalah satu-satunya cara aplikasi pemanggil berinteraksi dengan data. Iris tidak menyediakan akses langsung ke koneksi database mentah.

**Kriteria penerimaan:** Tidak ada cara bagi aplikasi pemanggil untuk menjalankan query database tanpa melalui fungsi yang disediakan Iris.

### FR-02 — Kepemilikan Skema (IR-02)

Seluruh struktur data — tabel, kolom, dan indeks — hanya bisa dibuat atau diubah melalui mekanisme migrasi resmi Iris. Aplikasi pemanggil tidak bisa mendefinisikan atau mengubah struktur datanya sendiri.

**Kriteria penerimaan:** Tidak ada perubahan struktur database yang terjadi di luar mekanisme migrasi Iris.

### FR-03 — Migrasi Bertahap dan Eksplisit (IR-03)

Perubahan skema dilakukan secara bertahap dan berurutan. Setiap perubahan bersifat permanen — tidak ada pembatalan diam-diam. Migrasi hanya dijalankan atas perintah eksplisit pemilik, tidak pernah otomatis.

**Kriteria penerimaan:** Migrasi tidak berjalan saat koneksi pertama kali dibuat. Menjalankan migrasi dua kali tidak menghasilkan error dan tidak mengubah data.

### FR-04 — Idempotency Penulisan (IR-04)

Data yang dikirim ulang karena gangguan tidak tercatat dua kali. Iris mengenali pengiriman duplikat dan mengembalikan data yang sudah ada.

**Kriteria penerimaan:** Mengirim permintaan penyimpanan data yang sama dua kali menghasilkan tepat satu catatan di database.

### FR-05 — Durabilitas Penulisan (IR-05)

Iris mengonfirmasi operasi tulis hanya setelah database memastikan data tersebut tersimpan secara permanen.

**Kriteria penerimaan:** Data yang mendapat konfirmasi tersimpan tidak hilang setelah proses atau server dimatikan paksa.

### FR-06 — Catatan Historis Tidak Berubah (IR-06)

Jenis data tertentu bersifat hanya-tambah. Iris menolak setiap upaya untuk mengubah atau menghapus catatan dari jenis data ini.

**Kriteria penerimaan:** Upaya memperbarui atau menghapus catatan historis menghasilkan penolakan dengan penjelasan yang jelas, tanpa mengubah data.

### FR-07 — Alur Status Terkendali (IR-07)

Perubahan status data hanya diizinkan mengikuti alur yang sudah ditetapkan aplikasi pemanggil. Status yang sudah final tidak bisa berubah ke status apapun.

**Kriteria penerimaan:** Upaya transisi ke status yang tidak diizinkan ditolak dengan pesan yang menyebut transisi mana yang tidak valid.

### FR-08 — Konfigurasi Aplikasi (IR-08)

Iris menyimpan konfigurasi aplikasi sebagai data terstruktur yang bisa dibaca dan diubah. Data rahasia seperti kata sandi dan kunci akses tidak disimpan sebagai konfigurasi.

**Kriteria penerimaan:** Konfigurasi yang tersimpan bisa dibaca kembali dengan nilai yang sama. Upaya menyimpan data rahasia sebagai konfigurasi ditolak.

### FR-09 — Validasi Konfigurasi (IR-09)

Aturan validasi konfigurasi — tipe nilai, apakah wajib, batas nilai, dan pilihan yang diizinkan — disimpan sebagai data, bukan dikodekan langsung. Konfigurasi yang melanggar aturan ditolak dengan penjelasan yang menyebut aturan mana yang dilanggar.

**Kriteria penerimaan:** Menyimpan nilai konfigurasi yang melanggar aturan menghasilkan penolakan beserta identitas aturan yang dilanggar. Mengubah aturan validasi berlaku untuk penyimpanan berikutnya.

### FR-10 — Aturan Masa Simpan (IR-10)

Pemilik menetapkan masa simpan per jenis data: permanen atau dihapus setelah jumlah hari tertentu. Default adalah permanen. Iris menolak penghapusan data yang belum melewati batas masa simpannya. Setiap penghapusan karena masa simpan dicatat.

**Kriteria penerimaan:** Data yang belum melewati batas masa simpan tidak bisa dihapus melalui operasi pembersihan. Setiap penghapusan karena masa simpan memiliki catatan di jejak audit.

### FR-11 — Backup dan Pemulihan (IR-11)

Iris menyediakan kemampuan untuk memicu backup ke penyimpanan yang disediakan Kiri. Pemulihan hanya bisa dijalankan atas perintah eksplisit pemilik.

**Kriteria penerimaan:** Backup menghasilkan snapshot data yang bisa digunakan untuk memulihkan ke titik waktu tersebut. Pemulihan tidak bisa dipicu oleh aplikasi pemanggil.

### FR-12 — Jejak Audit (IR-12)

Setiap tindakan administratif dicatat secara permanen: siapa yang melakukan, tindakan apa, pada entitas apa, dan kapan. Catatan audit tidak bisa diubah atau dihapus.

**Kriteria penerimaan:** Setiap tindakan administratif menghasilkan tepat satu entri audit. Tidak ada cara untuk mengubah atau menghapus entri audit yang sudah ada.

### FR-13 — Pelaporan Akses (IR-13)

Setiap operasi data dilaporkan ke Argus beserta nama operasi, jenis entitas, durasi, dan hasilnya. Kesalahan dilaporkan dengan konteks yang cukup untuk ditelusuri.

**Kriteria penerimaan:** Setiap operasi menghasilkan minimal satu laporan di Argus dengan durasi dan hasil yang terbaca.

### FR-14 — Abstraksi Backend (IR-14)

Aplikasi pemanggil tidak perlu mengetahui jenis database yang digunakan. Mengganti backend tidak memerlukan perubahan pada kode aplikasi pemanggil.

**Kriteria penerimaan:** Aplikasi pemanggil yang sama bisa berjalan dengan PostgreSQL maupun SQLite tanpa perubahan kode.

---

## 7. Model Entitas

Iris mengelola entitas-entitas berikut pada rilis pertama. Detail skema diputuskan di dokumen desain teknis.

| Entitas | Deskripsi |
|---|---|
| **User** | Pengguna yang bisa login. Memiliki identitas unik, email (unik, tidak peka huruf besar-kecil), nama lengkap, dan status keaktifan. Mendukung soft delete. |
| **Role** | Peran yang bisa ditetapkan ke user. Memiliki nama yang unik. |
| **Permission** | Aksi spesifik yang bisa diizinkan atau dilarang. Dinyatakan sebagai string aksi. |
| **Role–Permission** | Relasi many-to-many antara role dan permission. |
| **User–Role** | Relasi many-to-many antara user dan role. |

Entitas berikut direncanakan untuk pasca rilis pertama:

| Entitas | Deskripsi |
|---|---|
| **Config** | Konfigurasi aplikasi dalam bentuk key-value terstruktur. |
| **Config Rule** | Aturan validasi per konfigurasi: tipe, wajib/opsional, batas, dan pilihan yang diizinkan. |
| **Retention Rule** | Aturan masa simpan per jenis entitas. |
| **Audit Log** | Catatan permanen setiap tindakan administratif. |

---

## 8. Persyaratan Non-Fungsional

| Dimensi | Target | Cara Diukur |
|---|---|---|
| **Latensi** | P99 operasi tulis tunggal ≤ 50 ms | Log durasi di Argus |
| **Durabilitas** | Nol kehilangan data setelah konfirmasi tulis | Uji crash recovery |
| **Konsistensi** | Setiap operasi berhasil seluruhnya atau gagal seluruhnya | Uji rollback pada partial failure |
| **RPO** | ≤ 7 hari | Log timestamp backup terakhir |
| **RTO** | ≤ 20 menit | Uji pemulihan berkala |
| **Keamanan** | Kredensial tidak muncul di log atau kode sumber | Audit kode dan review log |
| **Isolasi akses** | Akses data hanya dari jaringan internal | Konfigurasi jaringan Kiri |
| **Pemisahan hak** | Hak akses operasional, migrasi, dan pembersihan data terpisah | Konfigurasi pengguna database |
| **Kompatibilitas** | Perubahan yang memaksa aplikasi pemanggil ikut berubah dirilis sebagai versi major baru | Semver |
| **Isolasi lingkungan** | Dev, staging, dan produksi tidak berbagi database | Konfigurasi lingkungan terpisah |

---

## 9. Strategi Pengujian

| Jenis | Ketentuan |
|---|---|
| **Unit test** | Hanya untuk logika murni yang tidak menyentuh database |
| **Integration test** | Wajib menggunakan database nyata; mock database tidak diizinkan karena tidak mendeteksi ketidaksesuaian skema |
| **Isolasi test** | Setiap integration test tidak boleh meninggalkan efek samping pada test lain |
| **Lingkungan** | Test tidak boleh menyentuh data produksi |
| **Regression** | Setiap bug produksi harus memiliki test yang mereproduksinya sebelum diperbaiki |

---

## 10. Batasan, Asumsi & Dependensi

### Batasan

- Iris hanya berupa SDK; tidak ada komponen server atau jaringan.
- Pelaporan dan penjadwalan dilakukan oleh Argus, bukan Iris.
- Infrastruktur disediakan sepenuhnya oleh Kiri.

### Asumsi

- Semua aplikasi pemanggil berjalan di platform Kiri.
- Volume data pada rilis pertama tergolong kecil.

### Dependensi

| Sistem | Peran |
|---|---|
| **Kiri** | Menyediakan database, penyimpanan backup, jaringan internal, dan kredensial |
| **Argus** | Menerima laporan akses dan kesalahan; menyediakan penjadwal untuk aplikasi pemanggil |

---

## 11. Di Luar Lingkup

- Aturan bisnis dan logika domain milik aplikasi pemanggil
- Keputusan tentang siapa yang boleh mengakses Iris — itu tanggung jawab aplikasi pemanggil
- Penyediaan infrastruktur (server, jaringan, penyimpanan, kredensial) — tanggung jawab Kiri
- Penjadwalan backup dan pembersihan data — tanggung jawab aplikasi pemanggil via Argus
- Antarmuka grafis, dashboard, dan analitik

---

## 12. Kriteria Rilis Pertama

Rilis pertama dinyatakan siap apabila seluruh kondisi berikut terpenuhi:

1. Semua persyaratan fungsional berlabel **Must** di BRD (IR-01 s/d IR-14) memiliki implementasi yang lulus integration test.
2. P99 latensi operasi tulis diukur dan ≤ 50 ms di lingkungan staging.
3. Satu siklus backup dan pemulihan penuh berhasil dijalankan dan terdokumentasi.
4. Tidak ada kredensial yang muncul di log atau kode sumber.
5. Semua migrasi rilis pertama berhasil diterapkan di staging.
6. Iris dapat dijalankan di lingkungan dev, staging, dan produksi dengan konfigurasi yang sepenuhnya terpisah.

---

## 13. Pertanyaan Terbuka

| ID | Pertanyaan | Status |
|---|---|---|
| PQ-01 | Bagaimana idempotency key didefinisikan untuk operasi selain pembuatan data baru — per operasi atau per sesi? | per operasi |
| PQ-02 | Apakah jejak audit perlu bisa di-query oleh aplikasi pemanggil lewat Iris, atau cukup bisa dilihat langsung oleh pemilik di database? | Boleh diquery |
| PQ-03 | Apakah konfigurasi cukup berbentuk key-value flat, atau perlu dikelompokkan per domain aplikasi? | Terbuka |
| PQ-04 | Apakah backup perlu mendukung pemulihan ke titik waktu tertentu, atau cukup snapshot berkala? | Snapshot berkala |

---

*Dokumen ini adalah turunan dari BRD Iris v0.1 dan menjadi acuan rilis pertama.*
