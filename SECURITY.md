# Kebijakan Keamanan & Privasi (`SECURITY.md`)

## Privasi Data e-KTP

Proyek **Rust KTP OCR API** dirancang dengan prinsip **privacy-by-design**:

- **100% Offline saat Runtime:** Seluruh proses deteksi dan pengenalan teks dijalankan secara lokal menggunakan ONNX Runtime. Tidak ada gambar, NIK, atau data pribadi yang dikirim ke layanan pihak ketiga.
- **Stateless & In-Memory:** Gambar KTP yang diunggah ke `POST /api/v1/ocr/ktp` diproses langsung di memori dan tidak disimpan ke database maupun disk.
- **Tidak Ada Data Pribadi di Log:** Aplikasi hanya mencatat jumlah field dan waktu proses, tidak pernah nilai field KTP. Log akses bawaan juga tidak mencatat IP klien, Referer, dan User-Agent; aktifkan dengan `LOG_CLIENT_IP=true` hanya bila memang diperlukan (mis. investigasi penyalahgunaan) dan tetapkan masa simpan lognya.
- **Foto Wajah Tidak Diproses:** Gambar KTP memuat foto wajah, tetapi API tidak memotong, menyimpan, atau mencocokkan wajah. Yang dikeluarkan hanya teks field.
- **NIK Hanya Dicek Strukturnya:** `meta.nikInfo.valid` berarti panjang, kode wilayah, tanggal lahir, dan nomor urut NIK masuk akal. Ini **bukan** verifikasi ke database Dukcapil dan tidak membuktikan NIK terdaftar atau milik orang di foto.
- **Tidak Disimpan di Cache:** Semua respons API membawa header `Cache-Control: no-store`.

## Kontrol Akses Bawaan

- **API key** (`API_KEY`): wajib untuk `POST /api/v1/ocr/ktp` bila diset. Key dibandingkan secara waktu-konstan dan bisa lebih dari satu (rotasi).
- **Bind lokal secara bawaan**: tanpa `SERVER_HOST`, server hanya mendengarkan `127.0.0.1`. Image Docker memakai `0.0.0.0`; bila tanpa `API_KEY`, server menulis peringatan di log.
- **Rate limit** per IP (`RATE_LIMIT_PER_MINUTE`), **batas antrean** (`OCR_MAX_QUEUE`) dan **timeout** OCR (`OCR_TIMEOUT_SECS`) untuk menahan penyalahgunaan CPU.
- **Validasi gambar**: format dicek dari isi berkas, dimensi dibaca dari header sebelum piksel di-decode (mencegah *decompression bomb*).
- **Swagger UI** bisa dimatikan dengan `ENABLE_SWAGGER=false`.

## Tanggung Jawab Deployment

Jika Anda men-deploy API ini ke jaringan publik/produksi, pastikan untuk mengisi `API_KEY`, melindungi trafik dengan **HTTPS/TLS** (API ini tidak menangani TLS sendiri), dan tidak mencatat (*logging*) payload gambar atau respons berisi data NIK di reverse proxy Anda.

## Kepatuhan UU Pelindungan Data Pribadi (UU No. 27 Tahun 2022)

> Bagian ini panduan teknis, bukan nasihat hukum. Konsultasikan penerapannya dengan petugas pelindungan data pribadi atau penasihat hukum organisasi Anda.

Perangkat lunak ini hanya alat. Kewajiban UU PDP (berlaku penuh sejak 17 Oktober 2024) ada pada **organisasi yang menjalankannya**: sebagai *pengendali data* bila memakai API untuk keperluan sendiri, atau sebagai *prosesor data* bila menjalankannya atas perintah klien (Pasal 51). Data di e-KTP termasuk data pribadi umum (nama, jenis kelamin, kewarganegaraan, agama, status perkawinan; Pasal 4 ayat 3), sedangkan foto wajah dan golongan darah dapat tergolong data pribadi spesifik (biometrik dan kesehatan; Pasal 4 ayat 2).

Sebelum memakai API pada data orang lain, pastikan:

1. **Dasar pemrosesan** (Pasal 20): misalnya persetujuan yang sah dari pemilik KTP, pelaksanaan perjanjian, atau kewajiban hukum (mis. *know your customer*). Proses hanya untuk tujuan itu.
2. **Pemberitahuan kepada pemilik data**: tujuan, jenis data yang diambil, berapa lama disimpan, dan hak-hak mereka (akses, koreksi, penghapusan, penarikan persetujuan).
3. **Data seminimal mungkin**: simpan hanya field yang benar-benar diperlukan dari respons API. Jangan simpan gambar KTP bila tidak wajib, dan hapus data ketika tujuannya selesai.
4. **Penilaian dampak (DPIA)** (Pasal 34): wajib bila pemrosesan berisiko tinggi, antara lain memproses data pribadi spesifik atau dalam skala besar.
5. **Keamanan** (Pasal 35): `API_KEY`, HTTPS, jaringan tertutup, dan log reverse proxy tanpa body request/response (lihat [Tanggung Jawab Deployment](#tanggung-jawab-deployment)).
6. **Pemberitahuan kegagalan pelindungan data** (Pasal 46): siapkan prosedur untuk memberi tahu pemilik data dan lembaga pengawas paling lambat 3 × 24 jam bila terjadi kebocoran.
7. **Pejabat pelindungan data pribadi** (Pasal 53): wajib ditunjuk bila pemrosesan dilakukan dalam skala besar, untuk pelayanan publik, atau melibatkan data pribadi spesifik.
8. **Pendaftaran PSE**: bila API dibuka sebagai layanan daring untuk publik, perhatikan kewajiban Penyelenggara Sistem Elektronik (PP No. 71 Tahun 2019).

### Data Kependudukan (UU Adminduk)

- Menyebarluaskan data kependudukan atau data pribadi penduduk tanpa hak diancam pidana (UU No. 24 Tahun 2013, Pasal 95A). Jangan mengunggah foto KTP asli atau hasil OCR-nya ke repo, issue, Colab, atau layanan pihak ketiga.
- API ini tidak terhubung ke database Dukcapil. Akses resmi ke data kependudukan hanya melalui perjanjian kerja sama dengan Ditjen Dukcapil (Permendagri No. 102 Tahun 2019).

### Data Latih Model

- Model recognition dilatih dari data **sintetis**: nama, alamat, dan NIK dibuat acak, dan yang dibuat hanya potongan baris teks, bukan gambar KTP utuh (lihat [training/README.md](training/README.md)).
- Menguji model dengan foto KTP asli juga termasuk pemrosesan data pribadi. Pakai KTP sendiri atau KTP yang pemiliknya sudah setuju secara tertulis, simpan hanya di mesin lokal (`docs/data-ktp/` diabaikan git), dan hapus setelah pengujian selesai.

## Melaporkan Kerentanan Keamanan

Jika Anda menemukan celah keamanan pada proyek ini:

1. **Jangan** mempublikasikan detail eksploitasi secara terbuka di GitHub Issues.
2. Laporkan melalui fitur **GitHub Security Advisories** (*Security → Advisories → Report a vulnerability*) pada repository ini, atau hubungi maintainer (`@byRAonly`) secara langsung.
3. Sertakan informasi yang membantu reproduksi:
   - Deskripsi kerentanan dan potensi dampaknya
   - Langkah reproduksi (PoC)
   - Versi/commit yang terdampak

Laporan akan ditinjau secepat mungkin dan perbaikan akan diprioritaskan sebelum pengungkapan publik.
