# 🦀 Rust KTP OCR API (Offline PP-OCRv6)

[![CI](https://github.com/byRAonly/rust-ktp-ocr/actions/workflows/ci.yml/badge.svg)](https://github.com/byRAonly/rust-ktp-ocr/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2021-orange.svg?logo=rust)](https://www.rust-lang.org/)
[![Actix-web](https://img.shields.io/badge/Actix--web-4-green.svg)](https://actix.rs/)
[![Docker](https://img.shields.io/badge/Docker-Ready-2496ED.svg?logo=docker&logoColor=white)](Dockerfile)
[![Offline](https://img.shields.io/badge/OCR-100%25_Offline-success.svg)](#fitur-utama)

REST API **OCR e-KTP Indonesia 100% offline** berbasis **Rust + Actix-web + ONNX Runtime (`oar-ocr`)** dengan model **PP-OCRv6** (`PP-OCRv6_det_small.onnx` + fine-tuned `ktp_rec.onnx`).

## Fitur Utama
- **Stateless & 100% offline** saat runtime (tanpa database, tanpa menyimpan gambar/NIK, tanpa mengirim data KTP ke pihak ketiga).
- **Ekstraksi 20 field e-KTP Indonesia** (`idNumber`, `name`, `bloodType`, `religion`, `gender`, `birthPlaceBirthday`, `province`, `city`, `district`, `village`, `rtrw`, `address`, `occupation`, `expiryDate`, `nationality`, `maritalStatus`, `placeOfBirth`, `birthday`, `issueDate`, `placeOfIssue`).
- **Validasi otomatis**:
  - `IMAGE_INVALID_FORMAT` — format wajib JPEG/JPG/PNG.
  - `IMAGE_INVALID_SIZE` — ukuran `< 15 MB` dan dimensi `100×100` s.d. `4096×4096`.
  - `OCR_NO_RESULT` — gagal menemukan field KTP pada gambar.
- **Verifikasi bawaan** (`meta`): dekode NIK, cek silang NIK dengan tanggal lahir/jenis kelamin/provinsi di kartu, skor keyakinan per field, dan peringatan untuk dicek manual.
- **Keamanan**: API key (`X-API-Key`), rate limit per IP, batas antrean & timeout OCR, `Cache-Control: no-store`, bind `127.0.0.1` secara bawaan.
- **Dokumentasi OpenAPI / Swagger UI** bawaan di `/swagger-ui/` (bisa dimatikan dengan `ENABLE_SWAGGER=false`).

## Cara Menjalankan (Docker)

```powershell
Copy-Item .env.example .env   # isi API_KEY untuk deployment yang bisa diakses orang lain
docker compose up -d --build
```

Akses Swagger UI di http://localhost:8081/swagger-ui/ atau uji langsung:

```powershell
curl.exe -X POST http://localhost:8081/api/v1/ocr/ktp -H "X-API-Key: <key>" -F "image=@path\to\ktp.jpg"
```

Lihat [docs/docker.md](docs/docker.md) untuk panduan Docker lebih detail dan [docs/api.md](docs/api.md) untuk referensi teknis lengkap.

## Contoh Respons JSON

### Sukses (`SUCCESS`)

```json
{
  "code": "SUCCESS",
  "transactionId": "550e8400e29b41d4a716446655440000",
  "message": "OK",
  "data": {
    "idNumber": "3171010101900001",
    "name": "JOHN DOE",
    "bloodType": "O",
    "religion": "ISLAM",
    "gender": "LAKI-LAKI",
    "birthPlaceBirthday": "JAKARTA, 01-01-1990",
    "province": "PROVINSI DKI JAKARTA",
    "city": "KOTA JAKARTA PUSAT",
    "district": "GAMBIR",
    "village": "GAMBIR",
    "rtrw": "001/002",
    "address": "JL MERDEKA NO 10",
    "occupation": "KARYAWAN SWASTA",
    "expiryDate": "SEUMUR HIDUP",
    "nationality": "WNI",
    "maritalStatus": "BELUM KAWIN",
    "placeOfBirth": "JAKARTA",
    "birthday": "01-01-1990",
    "issueDate": "15-09-2022",
    "placeOfIssue": "JAKARTA PUSAT"
  },
  "extra": null,
  "meta": {
    "elapsedMs": 2140,
    "fieldsFound": 20,
    "confidence": { "idNumber": 0.981, "name": 0.954 },
    "nikInfo": { "valid": true, "province": "DKI JAKARTA", "birthDate": "01-01-1990", "gender": "LAKI-LAKI" },
    "checks": [{ "check": "birthday", "status": "ok", "message": "Cocok: 01-01-1990" }],
    "warnings": []
  }
}
```

Isi `meta` di atas diringkas; format lengkapnya ada di [docs/api.md](docs/api.md#field-meta-hanya-pada-success).

### Validasi Gagal (`IMAGE_INVALID_FORMAT` / `IMAGE_INVALID_SIZE`)

```json
{
  "code": "IMAGE_INVALID_FORMAT",
  "transactionId": "550e8400e29b41d4a716446655440000",
  "message": "Format gambar tidak valid. Gunakan JPEG/JPG atau PNG.",
  "data": null,
  "extra": null
}
```

## Struktur Proyek

```text
├── .github/workflows/ci.yml    # GitHub Actions CI
├── docs/
│   ├── api.md                  # Referensi teknis & endpoint
│   ├── docker.md               # Panduan Docker & Docker Compose
│   ├── flow.md                 # Alur proses OCR (diagram Mermaid)
│   ├── referensi-data-dukcapil.md # Sumber daftar nilai baku (Permendagri 6/2026)
│   └── roadmap.md              # Catatan peningkatan & backlog
├── models/
│   ├── ktp_rec.onnx            # Model recognition hasil fine-tuning e-KTP
│   └── ktp_dict.txt            # Kamus karakter recognition
├── src/
│   ├── main.rs                 # Entrypoint Actix-web
│   ├── app.rs                  # Route, middleware & integration test
│   ├── config.rs               # Konfigurasi dari environment variable
│   ├── docs.rs                 # Dokumentasi OpenAPI / Swagger
│   ├── handlers/
│   │   ├── health.rs           # GET /api/v1/health, /api/v1/ready
│   │   └── ocr.rs              # POST /api/v1/ocr/ktp
│   ├── models/
│   │   └── ocr.rs              # KtpOcrResponse, KtpData, OcrMeta
│   ├── security/
│   │   ├── api_key.rs          # Middleware X-API-Key
│   │   └── rate_limit.rs       # Rate limit per IP
│   └── services/
│       ├── ktp_ocr.rs          # Validasi gambar + inferensi PP-OCRv6 ONNX
│       ├── ktp_parser.rs       # Parser 20 field e-KTP Indonesia
│       ├── nik.rs              # Dekode & validasi NIK
│       ├── verify.rs           # Cek silang NIK vs kartu & peringatan
│       └── fuzzy.rs            # Pencocokan ke daftar nilai resmi
├── training/
│   ├── README.md               # Panduan fine-tuning di Google Colab
│   └── train_ktp_colab.ipynb   # Notebook Google Colab (generator data sintetis sendiri)
├── Cargo.toml
├── Cargo.lock
├── Dockerfile
├── docker-compose.yml
├── LICENSE
└── SECURITY.md
```

## Dokumentasi Terkait

- [docs/api.md](docs/api.md) — Referensi teknis, endpoint, kode status, dan konfigurasi environment.
- [docs/flow.md](docs/flow.md) — Alur proses OCR dari unggahan sampai respons (diagram).
- [docs/docker.md](docs/docker.md) — Panduan menjalankan aplikasi menggunakan Docker & Docker Compose.
- [docs/roadmap.md](docs/roadmap.md) — Catatan progres & rencana pengembangan.
- [docs/referensi-data-dukcapil.md](docs/referensi-data-dukcapil.md) — Daftar nilai baku (pekerjaan, status perkawinan, agama, golongan darah) sesuai Permendagri No. 6 Tahun 2026.
- [training/README.md](training/README.md) — Panduan fine-tuning model recognition e-KTP di Google Colab.
- [SECURITY.md](SECURITY.md) — Kebijakan privasi data KTP & pelaporan kerentanan.

## Lisensi & Atribusi

Proyek ini dilisensikan di bawah **Apache License 2.0** — lihat berkas [LICENSE](LICENSE) untuk detail lengkap.

Atribusi komponen & dataset pihak ketiga:
- **PaddleOCR / PP-OCR** (Apache-2.0) — arsitektur dan bobot dasar deteksi/recognition teks.
- **`oar-ocr`** & **ONNX Runtime** — inferensi OCR secara lokal dan offline di Rust.
- **Data latih `models/ktp_rec.onnx`** — model saat ini (v3) di-*fine-tune* dari bobot `latin_PP-OCRv5_mobile_rec` sepenuhnya dengan data sintetis buatan generator di [`training/train_ktp_colab.ipynb`](training/train_ktp_colab.ipynb), tanpa dataset eksternal dan tanpa data orang sungguhan.
