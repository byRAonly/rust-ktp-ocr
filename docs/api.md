# 📖 Dokumentasi Teknis — Rust KTP OCR API

Dokumen ini merangkum arsitektur, konfigurasi environment, daftar endpoint, dan kode respons untuk **Rust KTP OCR API (Offline PP-OCRv6)**.

---

## 1. Arsitektur Singkat

Aplikasi ini adalah layanan **REST API stateless** berbasis Rust untuk membaca informasi dari gambar e-KTP Indonesia secara **100% offline**:

1. **HTTP Layer (`actix-web` + `actix-multipart`)** — Menerima unggahan gambar (`multipart/form-data`, field `image`) di `POST /api/v1/ocr/ktp`.
2. **Keamanan (`security/`)** — Rate limit per IP dan API key untuk endpoint OCR, serta batas antrean & timeout OCR.
3. **Validasi Gambar (`services/ktp_ocr.rs`)** — Memeriksa format file dari isinya (JPEG/PNG), ukuran file, dan dimensi gambar (dibaca dari header sebelum piksel di-decode), lalu menerapkan rotasi EXIF.
4. **Inferensi OCR Offline (`oar-ocr` + ONNX Runtime)** — Menjalankan model deteksi teks (`PP-OCRv6_det_small.onnx`) dan model recognition (`ktp_rec.onnx` + `ktp_dict.txt`) sepenuhnya di memori lokal.
5. **Parser e-KTP (`services/ktp_parser.rs`)** — Menyusun baris (dengan koreksi kemiringan foto), lalu memetakan teks OCR menjadi 20 field terstruktur (`KtpData`) dengan regex, heuristik tata letak, dan pencocokan fuzzy ke daftar resmi (agama, status, pekerjaan, provinsi).
6. **Verifikasi (`services/nik.rs`, `services/verify.rs`)** — Dekode NIK, cek silang NIK dengan isi kartu, skor keyakinan per field, dan peringatan.
7. **OpenAPI / Swagger UI (`utoipa` + `utoipa-swagger-ui`)** — Dokumentasi interaktif otomatis di `/swagger-ui/`.

> Tidak ada database, tidak ada penyimpanan berkas ke disk saat runtime, dan tidak ada panggilan ke API eksternal.

Diagram alur lengkap tiap tahap ada di [flow.md](flow.md).

---

## 2. Daftar Endpoint

| Method | Endpoint | Auth | Deskripsi |
| :--- | :--- | :--- | :--- |
| `GET` | `/api/v1/health` | – | Liveness: selalu 200 selama server hidup, `modelLoaded` menunjukkan status model |
| `GET` | `/api/v1/ready` | – | Readiness: 200 bila model OCR siap, 503 bila belum |
| `POST` | `/api/v1/ocr/ktp` | API key* | Ekstraksi OCR e-KTP (`multipart/form-data`, field `image`) |
| `GET` | `/swagger-ui/` | – | Dokumentasi interaktif Swagger UI (bisa dimatikan: `ENABLE_SWAGGER=false`) |
| `GET` | `/api-docs/openapi.json` | – | Spesifikasi OpenAPI JSON |

\* Wajib bila `API_KEY` diset. Kirim lewat header `X-API-Key: <key>` atau `Authorization: Bearer <key>`.

Semua respons di bawah `/api/v1` membawa header `Cache-Control: no-store` dan `X-Content-Type-Options: nosniff`, supaya data KTP tidak tersimpan di cache browser atau proxy.

---

## 3. Kode Respons (`POST /api/v1/ocr/ktp`)

Klien sebaiknya membaca field `code` di body. Status HTTP mengikuti jenis kesalahannya.

| HTTP | `code` | Keterangan |
| :--- | :--- | :--- |
| 200 | `SUCCESS` | Berhasil mengekstrak field e-KTP (`data` dan `meta` terisi). |
| 400 | `IMAGE_INVALID_FORMAT` | Field `image` tidak ada atau body multipart rusak. |
| 400 | `IMAGE_INVALID_SIZE` | Berkas kosong, atau dimensi di luar `100×100` s.d. `4096×4096`. |
| 401 | `UNAUTHORIZED` | API key tidak ada atau salah. |
| 413 | `IMAGE_INVALID_SIZE` | Ukuran berkas `>= MAX_IMAGE_MB` (bawaan 15 MB). |
| 415 | `IMAGE_INVALID_FORMAT` | Berkas bukan JPEG/PNG (dicek dari isi berkas, bukan nama file). |
| 422 | `OCR_NO_RESULT` | Gambar valid, tetapi tidak ada field e-KTP yang terdeteksi. |
| 429 | `RATE_LIMITED` | Melebihi `RATE_LIMIT_PER_MINUTE`. Lihat header `Retry-After`. |
| 500 | `INTERNAL_ERROR` | Kesalahan internal saat pemrosesan/inferensi OCR. |
| 503 | `SERVER_BUSY` | Antrean OCR penuh (`OCR_MAX_QUEUE`). Coba lagi setelah `Retry-After`. |
| 504 | `OCR_TIMEOUT` | OCR melewati `OCR_TIMEOUT_SECS`. |

> **Perubahan dari versi sebelumnya:** `OCR_NO_RESULT` dulu dikirim dengan HTTP 200, dan semua error validasi dengan HTTP 400. Nilai `code` tidak berubah, jadi klien yang memeriksa `code` tetap berjalan; klien yang memeriksa status HTTP perlu menyesuaikan.

### Field `meta` (hanya pada `SUCCESS`)

```json
"meta": {
  "elapsedMs": 2140,
  "imageWidth": 1280,
  "imageHeight": 806,
  "fieldsFound": 20,
  "confidence": { "idNumber": 0.981, "name": 0.954, "religion": 0.72 },
  "derivedFromNik": [],
  "nikInfo": {
    "valid": true,
    "provinceCode": "31",
    "province": "DKI JAKARTA",
    "regencyCode": "3171",
    "districtCode": "317101",
    "birthDate": "01-01-1990",
    "gender": "LAKI-LAKI",
    "serialNumber": "0001",
    "errors": []
  },
  "checks": [
    { "check": "nikFormat", "status": "ok", "message": "NIK 16 digit dan strukturnya valid." },
    { "check": "birthday", "status": "ok", "message": "Cocok: 01-01-1990" },
    { "check": "gender", "status": "ok", "message": "Cocok: LAKI-LAKI" },
    { "check": "province", "status": "ok", "message": "Cocok: DKI JAKARTA" }
  ],
  "warnings": []
}
```

- `confidence`: skor OCR (0–1) baris tempat nilai field ditemukan. Nilai yang dikoreksi ke daftar resmi (mis. `lSLAM` menjadi `ISLAM`) mendapat skor yang dikurangi sebanding dengan koreksinya. Field yang tidak bisa ditemukan barisnya tidak dicantumkan.
- `derivedFromNik`: field yang tidak terbaca di kartu sehingga diisi dari NIK (`birthday`, `gender`).
- `nikInfo.valid`: hanya cek **struktur** NIK (panjang, kode wilayah, tanggal lahir, nomor urut). Ini bukan verifikasi ke database Dukcapil, jadi tidak membuktikan NIK terdaftar atau milik orang di foto.
- `checks[].status`: `ok` (cocok), `warn` (tidak cocok atau NIK tidak valid), `skip` (tidak bisa dibandingkan).
- `warnings`: hal yang perlu dicek manual, misalnya resolusi rendah (lebar < 600 px), hasil cek silang yang tidak cocok, atau field yang terbaca terlalu sedikit.

---

## 4. Konfigurasi Environment

Salin `.env.example` menjadi `.env` untuk Docker Compose. Semua variabel opsional.

| Variabel | Default | Keterangan |
| :--- | :--- | :--- |
| `APP_PORT` | `8081` | Port host untuk Docker Compose (`docker-compose.yml`). |
| `SERVER_HOST` | `127.0.0.1` (Docker: `0.0.0.0`) | Alamat bind server. Bawaan hanya bisa diakses dari mesin itu sendiri. |
| `SERVER_PORT` | `8080` | Port server di dalam proses/container. |
| `API_KEY` | – | API key untuk endpoint OCR, minimal 16 karakter. Pisahkan dengan koma untuk rotasi. Kosong = tanpa autentikasi (server menulis peringatan di log bila juga terbuka ke jaringan). |
| `RATE_LIMIT_PER_MINUTE` | `60` | Batas request OCR per menit per IP. `0` = tanpa batas. |
| `TRUST_PROXY` | `false` | Pakai `X-Forwarded-For`/`Forwarded` sebagai IP klien. Aktifkan hanya di belakang reverse proxy, karena header ini bisa dipalsukan klien. |
| `CORS_ALLOWED_ORIGINS` | – | Origin browser yang diizinkan, dipisah koma (mis. `https://app.example.com`). Kosong = CORS mati. |
| `ENABLE_SWAGGER` | `true` | `false` untuk menyembunyikan Swagger UI & OpenAPI JSON di production. |
| `LOG_CLIENT_IP` | `false` | `true` untuk mencatat IP klien, Referer, dan User-Agent di log akses. Alamat IP termasuk data pribadi (UU PDP), jadi bawaannya tidak dicatat. |
| `MAX_IMAGE_MB` | `15` | Batas ukuran unggahan (1–50 MB). |
| `OCR_MAX_QUEUE` | `8` | Jumlah request OCR yang boleh diproses atau mengantre sekaligus. Lebih dari ini dijawab 503. |
| `OCR_TIMEOUT_SECS` | `30` | Batas waktu satu request OCR. |
| `OCR_MODEL_DIR` | `/app/models/ppocrv6` | Direktori model ONNX (`det.onnx`, `rec.onnx`, `dict.txt`). |
| `RUST_LOG` | `info` | Level log aplikasi (`error`, `warn`, `info`, `debug`). Nilai field KTP tidak pernah ditulis ke log. |

---

## 5. Cara Menjalankan

### Menggunakan Docker (Direkomendasikan)

```powershell
docker compose up -d --build
```

Panduan Docker lengkap tersedia di [docs/docker.md](docker.md).

### Uji Endpoint dengan cURL

```powershell
# Health check
curl.exe http://localhost:8081/api/v1/health

# OCR e-KTP (tambahkan header bila API_KEY diset)
curl.exe -X POST http://localhost:8081/api/v1/ocr/ktp -H "X-API-Key: <key>" -F "image=@path\to\ktp.jpg"
```

---

## 6. Fine-Tuning Model Recognition

Notebook Google Colab dan panduan lengkap untuk melatih ulang `models/ktp_rec.onnx` tersedia di [training/README.md](../training/README.md).
