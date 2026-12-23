# 🐳 Menjalankan Rust KTP OCR API di Docker

Proyek ini **stateless** (tanpa database) dan **100% offline saat runtime**. Seluruh kompilasi Rust dan pengunduhan model deteksi **PP-OCRv6** (diverifikasi SHA-256) dilakukan pada saat `docker build`. Model recognition hasil fine-tuning (`models/ktp_rec.onnx`) ikut disalin ke dalam image, dan container berjalan sebagai user non-root.

## 🚀 Menjalankan Aplikasi

```powershell
# (Disarankan) siapkan .env dan isi API_KEY
Copy-Item .env.example .env

# Build & jalankan container
docker compose up -d --build
```

Cek log aplikasi:
```powershell
docker compose logs -f rest-api
```

Hentikan container:
```powershell
docker compose down
```

## 📦 Deploy di VPS dengan Image GHCR

Setiap push ke `main` yang lolos CI otomatis membangun image dan mengirimnya ke GitHub Container Registry. Karena itu, VPS tidak perlu meng-compile Rust, yang berat untuk VPS ber-RAM kecil.

| Tag | Isi |
|---|---|
| `latest` | Commit terakhir di `main` |
| `sha-xxxxxxx` | Commit tertentu, untuk rollback |
| `0.2.1` dst. | Hanya bila membuat tag git `v0.2.1` |

Di VPS cukup ada `docker-compose.prod.yml` dan `.env`, tanpa clone repo:

```bash
# Pertama kali: ambil file compose & contoh .env, lalu isi API_KEY
curl -fsSLO https://raw.githubusercontent.com/byRAonly/rust-ktp-ocr/main/docker-compose.prod.yml
curl -fsSL -o .env https://raw.githubusercontent.com/byRAonly/rust-ktp-ocr/main/.env.example

# Deploy / update
docker compose -f docker-compose.prod.yml pull
docker compose -f docker-compose.prod.yml up -d
docker image prune -f   # hapus image lama
```

Rollback: isi `IMAGE_TAG=sha-xxxxxxx` di `.env`, lalu jalankan `pull` dan `up -d` lagi. Di `.env` hasil salinan `.env.example`, ubah `ENABLE_SWAGGER=true` menjadi `false` untuk production.

> Image pertama di GHCR bisa berstatus **private**. Cek di halaman profil GitHub → **Packages** → `rust-ktp-ocr` → **Package settings** → **Change visibility** → Public, supaya VPS bisa pull tanpa login.

## 🌐 Endpoint & Swagger UI

| Deskripsi | URL |
|---|---|
| **Swagger UI** | http://localhost:8081/swagger-ui/ |
| **OpenAPI JSON** | http://localhost:8081/api-docs/openapi.json |
| **Health Check** | http://localhost:8081/api/v1/health |
| **Readiness** | http://localhost:8081/api/v1/ready |
| **OCR e-KTP** | `POST http://localhost:8081/api/v1/ocr/ktp` |

Contoh uji via PowerShell:
```powershell
curl.exe -X POST http://localhost:8081/api/v1/ocr/ktp -H "X-API-Key: <key>" -F "image=@path\to\ktp.jpg"
```

*(Ubah port host lewat variabel `APP_PORT` di `.env`, default `8081`.)*

## 🔒 Checklist Production

- Isi `API_KEY` dengan key acak minimal 16 karakter (mis. `openssl rand -hex 32`).
- Set `ENABLE_SWAGGER=false`.
- Biarkan `LOG_CLIENT_IP=false` kecuali IP klien memang perlu dicatat; bila diaktifkan, tetapkan masa simpan log.
- Penuhi kewajiban UU PDP sebagai pengendali/prosesor data (dasar pemrosesan, DPIA, prosedur kebocoran 3 × 24 jam). Lihat [SECURITY.md](../SECURITY.md#kepatuhan-uu-pelindungan-data-pribadi-uu-no-27-tahun-2022).
- Pasang HTTPS di reverse proxy. Bila memakai reverse proxy, set `TRUST_PROXY=true` supaya rate limit memakai IP klien asli, dan pastikan port container tidak bisa diakses langsung dari luar.
- Sesuaikan `OCR_MAX_QUEUE`, `OCR_TIMEOUT_SECS`, dan `RATE_LIMIT_PER_MINUTE` dengan kapasitas CPU server.
- Arahkan health check orkestrator ke `/api/v1/ready`.

Daftar lengkap variabel ada di [api.md](api.md#4-konfigurasi-environment).
