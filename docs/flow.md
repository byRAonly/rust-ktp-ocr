# 🔄 Alur Proses OCR e-KTP

Dokumen ini menjelaskan apa yang terjadi sejak gambar KTP diunggah ke `POST /api/v1/ocr/ktp` sampai respons JSON dikirim. Diagram memakai [Mermaid](https://mermaid.js.org/) dan tampil langsung di GitHub.

Ringkasnya, satu request melewati lima tahap:

1. **Penjagaan** — rate limit, API key, dan slot antrean.
2. **Validasi gambar** — ukuran, format, dimensi, rotasi EXIF.
3. **OCR** — deteksi & pengenalan teks PP-OCRv6, lalu penyusunan baris.
4. **Parsing** — teks dipetakan ke 20 field e-KTP.
5. **Verifikasi** — dekode NIK, cek silang, skor keyakinan, peringatan.

---

## 1. Gambaran Umum

```mermaid
flowchart TD
    A(["Klien: POST /api/v1/ocr/ktp<br/>multipart, field image"]) --> B["Middleware HTTP<br/>Logger, CORS, header no-store"]
    B --> C{"Rate limit per IP"}
    C -- melebihi batas --> E429["429 RATE_LIMITED"]
    C -- lolos --> D{"API key valid?<br/>hanya bila API_KEY diset"}
    D -- tidak --> E401["401 UNAUTHORIZED"]
    D -- ya --> F{"Slot antrean OCR<br/>tersedia?"}
    F -- penuh --> E503["503 SERVER_BUSY"]
    F -- ada --> G["Baca field image<br/>secara streaming"]
    G --> H["Validasi & decode gambar"]
    H --> I["OCR PP-OCRv6<br/>di thread terpisah"]
    I --> J["Parser 20 field e-KTP"]
    J --> K{"Ada field<br/>yang terbaca?"}
    K -- tidak --> E422["422 OCR_NO_RESULT"]
    K -- ya --> L["Verifikasi:<br/>NIK, cek silang, keyakinan, peringatan"]
    L --> M(["200 SUCCESS<br/>data + meta"])
```

Endpoint `/api/v1/health` dan `/api/v1/ready` tidak melewati rate limit maupun API key.

---

## 2. Startup Server

```mermaid
flowchart LR
    A["Baca environment<br/>config.rs"] -->|tidak valid| X["Server berhenti<br/>dengan pesan error"]
    A --> B["Tulis ringkasan ke log<br/>host, API key, rate limit, antrean"]
    B --> C["Muat model ONNX<br/>det.onnx, rec.onnx, dict.txt"]
    C -->|berhasil| D["/api/v1/ready = 200"]
    C -->|gagal| E["/api/v1/ready = 503<br/>server tetap hidup"]
    D --> F["Mulai menerima request"]
    E --> F
```

- Model dimuat **sekali** saat startup (`init_engine`), bukan saat request pertama, sehingga request pertama tidak lambat dan orkestrator bisa memakai `/api/v1/ready`.
- Bila server bisa diakses dari jaringan tetapi `API_KEY` kosong, server menulis peringatan di log.

---

## 3. Penjagaan Request

Urutan middleware pada `/api/v1/ocr/*` (luar ke dalam):

| Urutan | Tahap | Lokasi | Gagal |
| :--- | :--- | :--- | :--- |
| 1 | Header `Cache-Control: no-store`, `X-Content-Type-Options: nosniff` | `app.rs` | – |
| 2 | Rate limit per IP (jendela 60 detik) | `security/rate_limit.rs` | 429 + `Retry-After` |
| 3 | API key (`X-API-Key` atau `Authorization: Bearer`) | `security/api_key.rs` | 401 |
| 4 | Slot antrean OCR (`OCR_MAX_QUEUE`) | `handlers/ocr.rs` | 503 + `Retry-After` |

Rate limit diletakkan di luar API key supaya percobaan menebak key juga ikut dibatasi. Slot antrean diambil **sebelum** unggahan dibaca, jadi server yang penuh langsung menolak tanpa menerima berkas.

---

## 4. Validasi Gambar

```mermaid
flowchart TD
    A["Stream field image"] --> B{"Content-Type part<br/>jpeg/png/octet-stream?"}
    B -- tidak --> X415["415 IMAGE_INVALID_FORMAT"]
    B -- ya --> C{"Ukuran >= MAX_IMAGE_MB?<br/>dicek per potongan"}
    C -- ya --> X413["413 IMAGE_INVALID_SIZE"]
    C -- tidak --> D{"Berkas kosong?"}
    D -- ya --> X400["400 IMAGE_INVALID_SIZE"]
    D -- tidak --> E{"Isi berkas JPEG/PNG?<br/>magic bytes"}
    E -- tidak --> X415
    E -- ya --> F{"Dimensi dari header<br/>100–4096 px?"}
    F -- tidak --> X400
    F -- ya --> G["Decode piksel"]
    G --> H["Terapkan orientasi EXIF"]
    H --> I(["Gambar siap OCR"])
```

- Format dicek dari **isi berkas**, bukan nama file.
- Dimensi dibaca dari **header** sebelum piksel di-decode, sehingga gambar raksasa (*decompression bomb*) ditolak tanpa menghabiskan memori.
- Orientasi EXIF memutar foto ponsel yang tersimpan miring.

---

## 5. OCR

Langkah ini berjalan di thread blocking (`spawn_blocking`) dengan batas waktu `OCR_TIMEOUT_SECS`. Bila waktu habis, klien menerima **504 OCR_TIMEOUT**. Inferensi yang sedang berjalan tidak bisa dibatalkan, jadi slot antreannya baru dilepas setelah inferensi benar-benar selesai.

```mermaid
flowchart TD
    A["Gambar"] --> B["Pra-proses<br/>lebar < 1400 px diperbesar ke 1400,<br/>direntang horizontal 1.2x,<br/>unsharp mask + kontras"]
    B --> C["PP-OCRv6<br/>deteksi box teks + pengenalan<br/>ktp_rec.onnx, satu inferensi sekaligus"]
    C --> D["Tiap box: teks, skor, koordinat,<br/>kemiringan tepi atas"]
    D --> E["Koreksi kemiringan<br/>median kemiringan box lebar, maks ~11°"]
    E --> F{"Box di kanan bawah?<br/>x >= 66% dan y >= 55% kartu"}
    F -- ya --> G["Blok penerbitan<br/>kota & tanggal terbit"]
    F -- tidak --> H["Blok utama<br/>header + kolom field"]
    G --> I["Susun per baris<br/>skor baris = skor box terendah"]
    H --> I
```

Letak kartu diperkirakan dari rentang koordinat semua teks, karena kartu sering hanya mengisi sebagian foto.

---

## 6. Parsing Field

Parser (`services/ktp_parser.rs`) membaca baris dari atas ke bawah, lalu mengisi field yang masih kosong lewat beberapa lapis cadangan.

```mermaid
flowchart TD
    A["Baris teks blok utama"] --> B["1. Header wilayah<br/>PROVINSI ..., KABUPATEN/KOTA ...<br/>hanya di awal baris & di atas NIK"]
    B --> C["2. Baris berlabel<br/>NIK, Nama, Tempat/Tgl Lahir, ..."]
    C --> C1{"Ejaan label<br/>persis cocok?"}
    C1 -- ya --> D["Ambil teks setelah label"]
    C1 -- tidak --> C2["Cocokkan fuzzy<br/>label >= 8 huruf, kemiripan >= 0.8<br/>mis. Tempat/Tgl Labir"]
    C2 --> D
    D --> E["3. Bersihkan & normalisasi nilai"]
    E --> F["4. Alamat multi-baris digabung"]
    F --> G["5. Cadangan posisi<br/>urutan baris KTP baku,<br/>mis. baris setelah NIK = Nama"]
    G --> H["6. Cadangan NIK<br/>cari deret 16 digit valid;<br/>tanggal lahir & jenis kelamin<br/>diisi dari NIK bila kosong"]
    H --> I["7. Cadangan isi<br/>kata kunci agama, status, WNI/WNA<br/>di baris mana pun"]
    I --> J["8. Blok penerbitan<br/>tanggal terbit & kota terbit"]
    J --> K(["KtpData 20 field<br/>+ daftar field dari NIK"])
```

Normalisasi nilai (langkah 3):

| Field | Normalisasi |
| :--- | :--- |
| NIK | Huruf mirip angka dikoreksi (`O`→`0`, `I`/`l`→`1`, `S`→`5`, `B`→`8`, ...), pilih potongan 16 digit yang strukturnya valid |
| Tanggal | Format `DD-MM-YYYY`, koreksi huruf mirip angka |
| RT/RW | Format `001/002` |
| Agama, status perkawinan, pekerjaan, provinsi | Dicocokkan fuzzy ke daftar resmi ([referensi-data-dukcapil.md](referensi-data-dukcapil.md)); teks yang tidak mirip nilai mana pun dikeluarkan apa adanya |
| Golongan darah | `0` → `O`, hanya nilai valid (`A`, `B`, `AB`, `O`, dengan/tanpa `+`/`-`, atau `-`) |
| Kewarganegaraan | `WN1`, `WNL`, ... → `WNI` |

Bila tidak ada satu pun field yang terisi, respons **422 OCR_NO_RESULT**.

---

## 7. Verifikasi & Respons

```mermaid
flowchart LR
    A["KtpData"] --> B["Dekode NIK<br/>provinsi, kab/kota, kecamatan,<br/>tanggal lahir, jenis kelamin, no. urut"]
    B --> C["Cek silang NIK vs kartu<br/>nikFormat, birthday, gender, province"]
    A --> D["Skor keyakinan per field<br/>skor baris tempat nilai ditemukan"]
    C --> E["Peringatan<br/>resolusi rendah, cek silang warn,<br/>field dari NIK, field terlalu sedikit"]
    B --> F(["meta"])
    C --> F
    D --> F
    E --> F
    A --> G(["data"])
```

Status cek silang:

| Status | Arti |
| :--- | :--- |
| `ok` | Nilai di kartu cocok dengan isi NIK |
| `warn` | Tidak cocok, atau NIK tidak valid: perlu dicek manual |
| `skip` | Tidak bisa dibandingkan: nilai di kartu tidak terbaca, atau nilainya justru diisi dari NIK (`derivedFromNik`) |

Contoh lengkap isi `meta` ada di [api.md](api.md#field-meta-hanya-pada-success).

---

## 8. Ringkasan Kode Respons

| Tahap | HTTP | `code` |
| :--- | :--- | :--- |
| Penjagaan | 429 | `RATE_LIMITED` |
| Penjagaan | 401 | `UNAUTHORIZED` |
| Penjagaan | 503 | `SERVER_BUSY` |
| Validasi | 400 | `IMAGE_INVALID_FORMAT` (field `image` tidak ada / multipart rusak) |
| Validasi | 400 | `IMAGE_INVALID_SIZE` (berkas kosong / dimensi di luar rentang) |
| Validasi | 413 | `IMAGE_INVALID_SIZE` (berkas terlalu besar) |
| Validasi | 415 | `IMAGE_INVALID_FORMAT` (bukan JPEG/PNG) |
| OCR | 504 | `OCR_TIMEOUT` |
| OCR | 500 | `INTERNAL_ERROR` |
| Parsing | 422 | `OCR_NO_RESULT` |
| Selesai | 200 | `SUCCESS` |

---

## Privasi di Sepanjang Alur

- Gambar hanya ada di memori selama request; tidak ditulis ke disk.
- Log hanya berisi jumlah field dan waktu proses, tidak pernah nilai field KTP.
- Tidak ada panggilan ke layanan luar; seluruh inferensi berjalan lokal.
- Respons membawa `Cache-Control: no-store` agar tidak tersimpan di cache browser atau proxy.

## Peta Kode

| Tahap | Berkas |
| :--- | :--- |
| Konfigurasi & startup | [`src/config.rs`](../src/config.rs), [`src/main.rs`](../src/main.rs) |
| Route & middleware | [`src/app.rs`](../src/app.rs), [`src/security/`](../src/security/) |
| Handler & kode respons | [`src/handlers/ocr.rs`](../src/handlers/ocr.rs) |
| Validasi gambar & OCR | [`src/services/ktp_ocr.rs`](../src/services/ktp_ocr.rs) |
| Parsing | [`src/services/ktp_parser.rs`](../src/services/ktp_parser.rs), [`src/services/fuzzy.rs`](../src/services/fuzzy.rs) |
| Verifikasi | [`src/services/nik.rs`](../src/services/nik.rs), [`src/services/verify.rs`](../src/services/verify.rs) |
