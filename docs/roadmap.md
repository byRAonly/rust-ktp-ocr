# 📝 Catatan Peningkatan (Roadmap)

Daftar catatan dan saran pengembangan untuk proyek **Rust KTP OCR API (Offline PP-OCRv6)**.

## Status Struktur Saat Ini

```text
├── .github/workflows/ci.yml    # GitHub Actions CI (fmt, clippy, test)
├── docs/                       # Dokumentasi teknis, Docker, dan roadmap
├── models/
│   ├── ktp_rec.onnx            # Model recognition hasil fine-tuning e-KTP
│   └── ktp_dict.txt            # Kamus karakter recognition
├── training/
│   ├── README.md               # Panduan fine-tuning di Google Colab
│   └── train_ktp_colab.ipynb   # Notebook Google Colab
├── src/
│   ├── main.rs                 # Entrypoint server Actix-web & routing
│   ├── docs.rs                 # Dokumentasi OpenAPI / Swagger UI (utoipa)
│   ├── handlers/
│   │   ├── health.rs           # GET /api/v1/health
│   │   └── ocr.rs              # POST /api/v1/ocr/ktp (multipart upload)
│   ├── models/
│   │   └── ocr.rs              # KtpOcrResponse, KtpData (20 field)
│   └── services/
│       ├── ktp_ocr.rs          # Validasi gambar & inferensi PP-OCRv6 ONNX (oar-ocr)
│       └── ktp_parser.rs       # Parser 20 field e-KTP Indonesia (regex & heuristik)
├── Cargo.toml
├── Dockerfile
└── docker-compose.yml
```

---

## Checklist Progres

### Sudah Selesai
- [x] **Stateless Offline OCR API:** Tanpa database, inferensi 100% lokal dengan PP-OCRv6 ONNX (`oar-ocr`).
- [x] **Ekstraksi 20 Field e-KTP:** Parser khusus format e-KTP Indonesia di `services/ktp_parser.rs`.
- [x] **Validasi Gambar & Kontrak Respons:** Penanganan `IMAGE_INVALID_FORMAT`, `IMAGE_INVALID_SIZE`, dan `OCR_NO_RESULT`.
- [x] **Fine-Tuned Model Support:** Mount `models/ktp_rec.onnx` dan `models/ktp_dict.txt` via Docker Compose serta notebook pelatihan di `training/`.
- [x] **Dokumentasi OpenAPI / Swagger UI:** Tersedia di `/swagger-ui/`.
- [x] **Docker & Konfigurasi Aman:** `Dockerfile`, `docker-compose.yml`, `.env.example`, `.gitignore`, dan `.dockerignore`.
- [x] **Unit & Integration Test:** Parser (variasi typo OCR), dekode NIK, cek silang, fuzzy match, config, rate limit, serta endpoint (`src/app.rs`).
- [x] **Struct `Config` terstruktur:** Semua environment variable dibaca di `src/config.rs`.
- [x] **CORS (`actix-cors`):** Aktif bila `CORS_ALLOWED_ORIGINS` diisi.
- [x] **Keamanan:** API key (`X-API-Key`/Bearer), rate limit per IP, batas antrean & timeout OCR, `Cache-Control: no-store`, bind `127.0.0.1` secara bawaan, Swagger bisa dimatikan, container non-root.
- [x] **Commit `Cargo.lock`:** Build CI & Docker memakai `--locked`.
- [x] **Akurasi:** Rotasi EXIF, koreksi kemiringan baris, pencocokan ke daftar resmi (agama, status, pekerjaan, provinsi).
- [x] **Respons diperkaya (`meta`):** Skor keyakinan per field, dekode NIK, cek silang NIK vs kartu, peringatan.
- [x] **Readiness:** Model dimuat saat startup, `GET /api/v1/ready`.
- [x] **Model di Docker konsisten:** Image memakai `ktp_rec.onnx` yang sama dengan compose; model deteksi diverifikasi SHA-256.

### Rencana Peningkatan Teknis
- [x] **Latih model v3:** Notebook v3 (generator sintetis sendiri, kosakata Permendagri 6/2026, 100.000 baris, 6 epoch di L4). Akurasi validasi sintetis 98,22% (`norm_edit_dis` 0,9979). Pada 1.000 baris uji terpisah ber-font Arial asli: 97,0% baris benar vs 89,4% model lama (NIK 99,2% vs 95,5%, tanggal 100% vs 92,8%). `models/ktp_rec.onnx` sudah diganti; kamus karakter tidak berubah.
- [ ] **Uji model v3 pada foto KTP asli:** Bandingkan dengan model lama secara lokal pada foto KTP milik sendiri/yang sudah disetujui pemiliknya. Model lama tidak ada di repo; bila hasil v3 lebih buruk, latih ulang dengan generator yang disesuaikan.
- [ ] **Test end-to-end dengan model:** Uji akurasi di CI memakai gambar sintetis dari generator notebook, dengan kunci jawaban.
- [ ] **Rotasi 90°/180° otomatis:** Foto yang tidak punya tag EXIF tetapi tersimpan miring belum ditangani.
- [ ] **Rate limit terdistribusi:** Rate limit saat ini disimpan di memori per instance; untuk banyak replika perlu Redis atau API gateway.

### Persiapan Rilis GitHub
- [x] **Tambahkan `LICENSE`:** Apache License 2.0 (`Copyright 2026 byRAonly`) dan `license = "Apache-2.0"` di `Cargo.toml`.
- [x] **Tambahkan Badge di `README.md`:** Badge License, Rust, Actix-web, Docker, dan Offline OCR.
- [x] **GitHub Actions CI (`.github/workflows/ci.yml`):** Otomatis jalankan `cargo fmt --check`, `cargo clippy`, dan `cargo test`.
- [x] **Dokumentasi Pendukung:** `SECURITY.md` serta penataan dokumentasi ke folder `docs/` dan `training/`.
- [ ] **Cek ukuran file model:** `models/ktp_rec.onnx` saat ini 54.28 MB (di bawah batas 100 MB GitHub; pertimbangkan Git LFS / GitHub Releases jika sering diperbarui).
