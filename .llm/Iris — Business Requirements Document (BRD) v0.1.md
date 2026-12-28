# Iris — Business Requirements Document (BRD) v0.1

Dec 7, 2026 · @Suberlin Sinaga

## Ringkasan eksekutif

Iris adalah layanan akses data bersama untuk semua aplikasi milik pemilik. Setiap aplikasi menyimpan dan membaca datanya lewat Iris, tidak langsung ke tempat penyimpanan data. Dengan begitu struktur data, aturan, dan jejak perubahannya dikelola di satu tempat.

Iris menjamin lima hal: data tidak tercatat ganda, catatan historis tidak bisa diubah, perubahan struktur data terkendali, konfigurasi tervalidasi, dan data bisa dipulihkan. Pemilik juga mengatur berapa lama setiap jenis data disimpan.

Iris tidak memutuskan arti data; aturan bisnis tetap milik aplikasi pemanggil. Pilihan teknologi dan rancangan teknisnya diputuskan di PRD Iris.

## Tujuan bisnis & metrik keberhasilan

Tujuan utamanya: semua aplikasi mengakses data dengan aman, konsisten, dan dapat diaudit, lewat satu pintu. Semua indikator diukur pada Iris sendiri.

| ID | Tujuan bisnis | Indikator keberhasilan | Target |
| --- | --- | --- | --- |
| IG-1 | Satu pintu akses data | Akses data aplikasi yang tidak lewat Iris, kecuali perubahan konfigurasi langsung oleh pemilik | 0 |
| IG-2 | Iris sumber kebenaran tunggal (SSOT) struktur data | Struktur data aplikasi yang dibuat atau diubah tanpa lewat Iris | 0 |
| IG-3 | Tidak ada data ganda | Data yang tercatat dua kali karena dikirim ulang | 0 |
| IG-4 | Catatan historis tidak berubah | Catatan historis yang diubah atau dihapus di luar aturan masa simpan | 0 |
| IG-5 | Akses cepat | Waktu menyimpan satu data, persentil 99 | ≤ 50 ms |
| IG-6 | Perubahan struktur data aman | Perubahan struktur yang gagal atau merusak data di produksi | 0 |
| IG-7 | Data bisa dipulihkan | Data yang hilang saat pemulihan (RPO) dan lama pemulihan (RTO) | RPO ≤ 7 hari, RTO ≤ 20 menit |

## Ruang lingkup

Iris mengurus bagaimana data didefinisikan, disimpan, dibaca, dan dijaga keutuhannya. Iris tidak memutuskan apa arti data itu.

### Dalam lingkup

- Satu pintu untuk menyimpan dan membaca data semua aplikasi
- Pengelolaan struktur data: struktur data setiap aplikasi ditetapkan dan diubah hanya lewat Iris, secara terencana dan tercatat
- Perlindungan keutuhan data: tidak ada data ganda, catatan historis tidak bisa diubah, dan perubahan status hanya mengikuti alur yang diizinkan
- Aturan masa simpan per jenis data, ditentukan pemilik
- Backup dan pemulihan data
- Jejak audit atas setiap tindakan administratif
- Pelaporan setiap akses data dan kesalahannya

### Di luar lingkup

- Aturan bisnis dan logika domain aplikasi pemanggil
- Menentukan aplikasi atau komponen mana yang boleh mengakses Iris; itu diatur aplikasi pemanggil
- Menyediakan infrastruktur: server, jaringan, tempat penyimpanan, dan kredensial (platform Kiri)
- Menjadwalkan backup dan pembersihan data; itu dilakukan aplikasi pemanggil
- Analitik, dashboard, dan antarmuka pengaturan

## Konteks sistem

&#91;embedded content: konteks sistem Iris · aplikasi, Iris, penyimpanan data\]

Aplikasi menyimpan dan membaca data hanya lewat Iris. Iris menyimpan data di tempat penyimpanan yang disediakan Kiri, dan melaporkan setiap akses ke Argus.

## Stakeholder & aktor

| Aktor | Jenis | Hubungan dengan Iris |
| --- | --- | --- |
| Aplikasi pemanggil | Sistem internal | Menyimpan dan membaca data lewat Iris; menjadwalkan backup dan pembersihan data |
| Argus | Sistem internal | Menerima laporan kesalahan dan jejak setiap akses data; menyediakan penjadwal |
| Kiri | Platform | Menyediakan server, tempat penyimpanan data dan backup, jaringan, serta kredensial |
| Pemilik | Manusia | Menyetujui dan menjalankan perubahan struktur data, menjalankan pemulihan, mengatur konfigurasi dan masa simpan, memeriksa audit |

## Kebutuhan bisnis

Prioritas memakai MoSCoW: Must untuk rilis pertama, Should segera setelahnya, dan Could bila waktu memungkinkan.

| ID | Kebutuhan | Prioritas |
| --- | --- | --- |
| IR-01 | Semua aplikasi menyimpan dan membaca data hanya lewat Iris. Satu-satunya pengecualian: pemilik boleh mengubah tabel tertentu secara langsung (IR-08) | Must |
| IR-02 | Struktur data setiap aplikasi ditetapkan di Iris. Aplikasi tidak boleh membuat atau mengubah struktur datanya sendiri | Must |
| IR-03 | Perubahan struktur data dilakukan bertahap, berversi, dan tidak bisa dibalik secara diam-diam. Perubahan hanya dijalankan atas perintah eksplisit pemilik, tidak otomatis | Must |
| IR-04 | Data yang dikirim ulang, misalnya karena gangguan jaringan, tidak tercatat dua kali | Must |
| IR-05 | Data yang sudah dinyatakan tersimpan tidak hilang, termasuk bila sistem mati sesaat setelahnya | Must |
| IR-06 | Jenis data tertentu bisa ditetapkan sebagai catatan historis: tidak bisa diubah atau dihapus, kecuali oleh aturan masa simpan | Must |
| IR-07 | Perubahan status data hanya mengikuti alur yang diizinkan; status yang sudah final tidak bisa berubah. Alur statusnya ditentukan aplikasi pemanggil | Must |
| IR-08 | Konfigurasi aplikasi disimpan dan dikelola oleh Iris. Pemilik bisa mengubahnya lewat Iris, lewat kanal aplikasi (misalnya bot Telegram), atau secara langsung. Data rahasia seperti kata sandi dan kunci akses tidak disimpan sebagai konfigurasi | Must |
| IR-09 | Aturan validasi konfigurasi (jenis nilai, wajib atau tidak, batas, dan pilihan yang diizinkan) dikelola sebagai data dan menjadi satu-satunya sumber aturan. Konfigurasi yang melanggar ditolak dengan penjelasan yang menyebut aturannya | Must |
| IR-10 | Masa simpan diatur pemilik per jenis data: permanen, atau dihapus setelah N hari, dengan batas minimum dan maksimum. Default permanen. Setiap penghapusan tercatat | Must |
| IR-11 | Data bisa di-backup dan dipulihkan. Pemulihan hanya dijalankan atas perintah pemilik, dan prosedurnya diuji berkala | Must |
| IR-12 | Setiap tindakan administratif (perubahan struktur, backup, pemulihan, pembersihan data, perubahan konfigurasi dan aturannya) tercatat beserta pelaku dan waktunya | Must |
| IR-13 | Setiap akses data dan kesalahannya dilaporkan ke Argus, sehingga bisa ditelusuri bersama proses aplikasi pemanggil | Must |
| IR-14 | Jenis tempat penyimpanan data bisa diganti atau ditambah tanpa mengubah aplikasi pemanggil | Must |
| IR-15 | Iris bisa diuji otomatis tanpa menyentuh data produksi | Should |
| IR-16 | Pemilik bisa menjalankan perubahan struktur, backup, dan pemulihan lewat perintah langsung, tanpa menulis kode | Could |

## Kebutuhan non-fungsional

- **Keandalan:** data yang sudah dikonfirmasi tersimpan tidak hilang saat terjadi restart atau gangguan.
- **Konsistensi:** setiap operasi berhasil seluruhnya atau tidak sama sekali; tidak ada data yang tersimpan setengah.
- **Kinerja:** menyimpan satu data selesai ≤ 50 ms (persentil 99). Proses berat tidak boleh memperlambat akses data biasa.
- **Penanganan gangguan:** saat tempat penyimpanan data tidak tersedia, Iris segera memberi tahu aplikasi dengan pesan yang jelas, tidak menggantung. Tindakan selanjutnya diputuskan aplikasi.
- **Pemulihan:** RPO ≤ 7 hari (backup minimal sekali seminggu) dan RTO ≤ 20 menit.
- **Keamanan:** kredensial tidak pernah muncul di kode atau log. Akses data hanya dari jaringan internal. Hak akses dipisah antara pemakaian sehari-hari, perubahan struktur, dan pembersihan data.
- **Observabilitas:** setiap akses data tercatat dengan waktu, durasi, dan hasilnya. Kesehatan layanan bisa diperiksa kapan saja.
- **Lingkungan:** Iris berjalan di lingkungan dev, staging, dan produksi dengan pengaturan terpisah.
- **Kompatibilitas:** perubahan yang memaksa aplikasi pemanggil ikut berubah dirilis sebagai versi besar baru.

## Batasan, asumsi, dan dependensi

### Batasan yang sudah ditetapkan

- Iris hanya berupa SDK. Dimana table yang dikelola iris ada di platform Kiri.
- Pelaporan kesalahan, jejak akses, dan penjadwalan memakai Argus.
- Pilihan teknologi diputuskan di PRD Iris, bukan di dokumen ini.

### Ketetapan

- Struktur data hanya ditetapkan dan diubah lewat Iris, secara langsung dan eksplisit.
- Aplikasi tidak mengakses data di luar Iris. Pengecualiannya hanya perubahan konfigurasi langsung oleh pemilik.
- Konfigurasi, aturan konfigurasi, dan aturan masa simpan dikelola sebagai data.
- Perubahan struktur data dan pemulihan saat ini dijalankan manual atas perintah pemilik.
- Iris menyediakan backup dan pemulihan; Kiri menyediakan tempat menyimpan backup.

### Asumsi

- Aplikasi pemanggil berjalan di platform Kiri.
- Volume data rilis pertama kecil.

### Dependensi

- Kiri: server, tempat penyimpanan data dan backup, jaringan internal, dan kredensial
- Argus: pelaporan kesalahan, jejak akses, dan penjadwal

## Risiko & mitigasi

| Risiko | Dampak | Mitigasi |
| --- | --- | --- |
| Tempat penyimpanan data tidak tersedia | Aplikasi tidak bisa menyimpan atau membaca data | Pemeriksaan kesehatan, pemberitahuan cepat ke aplikasi, dan pemulihan layanan otomatis |
| Data ganda karena pengiriman ulang | Data tidak akurat | Penanda unik untuk setiap data |
| Catatan historis berubah atau terhapus | Jejak audit tidak bisa dipercaya | Pembatasan hak akses dan backup |
| Konfigurasi salah diubah langsung | Aplikasi berjalan dengan nilai yang keliru | Validasi terhadap aturan konfigurasi dan penolakan dengan pesan yang jelas |
| Proses berat memperlambat akses biasa | Akses data melambat | Pemisahan sumber daya dan pemantauan durasi |
| Data tumbuh tanpa batas | Tempat penyimpanan penuh dan akses melambat | Aturan masa simpan per jenis data |
| Perubahan struktur merusak data produksi | Aplikasi gagal atau data hilang | Perubahan bertahap, diuji di dev dan staging, dan backup sebelum perubahan |
| Struktur data dan aplikasi tidak sinkron | Aplikasi gagal saat berjalan | Versi Iris dikunci per aplikasi dan diuji sebelum dipakai |
| Kredensial bocor | Akses tidak sah ke data | Kredensial dikelola Kiri, tidak muncul di log, dan akses hanya dari jaringan internal |
| Kerusakan tempat penyimpanan | Data hilang | Backup berkala dan uji pemulihan berkala |

## Pertanyaan terbuka & langkah berikutnya

### Pertanyaan terbuka

Tidak ada pertanyaan terbuka di tingkat bisnis. Pilihan teknis diputuskan di PRD Iris.

### Langkah berikutnya

1. Tinjau BRD ini secara menyeluruh dan tetapkan sebagai v1.0.
2. Susun PRD Iris: pilihan teknologi, rancangan struktur data, antarmuka untuk aplikasi, cara perubahan struktur, konfigurasi, masa simpan, backup, pemulihan, audit, dan pengujian.
3. Bangun Iris sesuai PRD.
