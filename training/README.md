# 📘 Panduan Lengkap Fine-Tuning OCR e-KTP Indonesia di Google Colab

Dokumen ini menjelaskan cara melatih ulang (*fine-tuning*) model OCR recognition khusus e-KTP Indonesia menggunakan **Google Colab GPU** dan memasang hasilnya (`.onnx`) langsung ke server **Rust KTP OCR API** tanpa mengubah kode Rust.

Sejak notebook v3, data latih **dibuat sendiri oleh generator sintetis** di notebook (tidak ada unduhan dataset eksternal). Kosakatanya mengikuti Permendagri No. 6 Tahun 2026 ([docs/referensi-data-dukcapil.md](../docs/referensi-data-dukcapil.md)). Semua nama, alamat, dan NIK dibuat acak, dan yang dibuat hanya potongan baris teks, bukan gambar KTP utuh.

---

## 1. Persiapan Google Colab

1. Buka [https://colab.research.google.com/](https://colab.research.google.com/) dan login dengan akun Google Anda.
2. Klik **Upload notebook** → pilih file `training/train_ktp_colab.ipynb`.
3. Pilih GPU:
   - Klik menu **Runtime → Change runtime type**.
   - **Runtime type:** `Python 3`
   - **Hardware accelerator:** pilih **`L4 GPU`** (rekomendasi untuk Colab Pro, ~2,7 compute units/jam) atau **`T4 GPU`** (gratis/hemat).
   - Klik **Save**.
4. Cek sisa kuota compute units kapan saja lewat menu **Runtime → View resources** (ikon RAM/Disk di pojok kanan atas).

---

## 2. Alur Sel Notebook (`train_ktp_colab.ipynb`)

Disarankan menjalankan **satu per satu** (klik tombol **▶** di kiri sel atau tekan `Shift + Enter`) agar mudah memantau setiap tahap:

| Sel | Fungsi | Estimasi Waktu |
|---|---|---|
| **Sel 1** | Cek GPU (`nvidia-smi`), install `paddlepaddle-gpu` (CUDA 12.6), `onnx`, `onnxruntime`, `paddle2onnx`, `opencv`, `pillow`. | ~2–4 menit |
| **Sel 2** | Clone repository resmi `PaddleOCR` dan install `requirements.txt`. | ~1 menit |
| **Sel 3** | **Generator sintetis**: membuat **100.000 gambar baris latih + 5.000 validasi** bergaya KTP (nilai, `: nilai`, label, `label : nilai`, header provinsi/kabupaten, blok penerbitan, ~12% string acak). NIK diberi porsi ~15%, tanggal memakai kalender sah (termasuk 29–31), dan separuh nama/tempat dibuat dari suku kata acak agar model tidak menghafal kosakata. Augmentasi: latar kartu berpola, font Arial-like/condensed/OCR-A, sisa baris tetangga & tepi terpotong seperti kotak deteksi, perspektif, silau, blur, resolusi rendah, JPEG, peregangan 1,2x serta penajaman + kontras seperti API. Validasi dibuat dengan seed terpisah, bukan potongan data latih. Jumlah diatur lewat `NUM_TRAIN` / `NUM_VAL`; gambar dibuat paralel di semua CPU. | ~3–8 menit |
| **Sel 4** | Unduh bobot awal (*pretrained checkpoint*) `latin_PP-OCRv5_mobile_rec_pretrained.pdparams`. | ~10 detik |
| **Sel 5** | Jalankan **Fine-Tuning** (`tools/train.py`). 6 epoch (~6.500 step; batch rata-rata ~95 karena sampler multi-skala). Bobot terbaik otomatis disimpan ke `/content/output/ktp_rec/best_accuracy` setiap evaluasi (tiap 1.000 step). | ~2 jam 30 menit di L4 *(bisa distop lebih awal saat `best_accuracy` > 0,97 dan tidak naik lagi)* |
| **Sel 6** | Export `best_accuracy` ke format inference → konversi ke **`ktp_rec.onnx`** via `paddle2onnx` → unduh **`ktp_dict.txt`** → verifikasi bisa dimuat oleh `onnxruntime`. | ~30 detik |
| **Sel 7** | Otomatis mengunduh `ktp_rec.onnx` dan `ktp_dict.txt` lewat browser Chrome ke folder `Downloads`. | ~10 detik |

---

## 3. Cara Membaca Log Training (Sel 5)

Contoh baris log saat training berjalan:

```text
epoch: [1/6], global_step: 220, lr: 0.000079, acc: 0.953125, norm_edit_dis: 0.992501,
CTCLoss: 0.442148, NRTRLoss: 1.009348, loss: 1.449555, ips: 80.23 samples/s,
eta: 1:41:06, max_mem_reserved: 16258 MB
```

Artinya setiap metrik:

| Istilah | Arti Sederhana | Target yang Bagus |
|---|---|---|
| **`epoch: [1/6]`** | **1 Epoch** = model sudah selesai belajar membaca **seluruh data training 1 putaran penuh** (~100.000 baris teks). `[1/6]` artinya sedang di putaran ke-1 dari rencana 6 putaran. | Biasanya di epoch 2–4 akurasi sudah sangat tinggi. |
| **`global_step: 220`** | Jumlah *batch* (paket ~95–128 gambar sekaligus) yang sudah diproses sejak awal training. Setiap 1.000 step, model diuji pada data validasi (`val_list.txt`). | Bertambah terus setiap ~1 detik. |
| **`lr` (Learning Rate)** | Besar langkah pembaruan bobot model. Di awal naik perlahan (*warmup*), lalu turun pelan (*cosine decay*) agar model stabil. | Otomatis diatur oleh PaddleOCR. |
| **`acc` (Accuracy)** | Persentase baris teks yang **100% cocok persis** (termasuk semua huruf, angka, dan **spasi**). `0.9531` = **95,31%** baris benar sempurna. | **Semakin mendekati `1.0` semakin bagus** (`> 0.96` sudah sangat baik). |
| **`norm_edit_dis`** | Kemiripan tingkat karakter (*Normalized Edit Distance*). `0.9925` = **99,25%** karakter sudah benar (hanya meleset ~1 huruf dari ratusan karakter). | **Semakin mendekati `1.0` semakin bagus.** |
| **`loss` (Total Loss)** | **Tingkat kesalahan** model saat menebak teks. Semakin besar = semakin banyak salah; semakin kecil = model makin pintar. | **Harus terus turun** (misal dari `10.9` → `1.4` → `< 0.5`). |
| **`CTCLoss` & `NRTRLoss`** | Komponen penyusun `loss`. `CTCLoss` melatih kepala pembacaan utama (yang dipakai saat export ke ONNX); `NRTRLoss` adalah kepala bantu (*auxiliary*) agar fitur visual lebih tajam selama training. | Keduanya turun seiring bertambahnya step. |
| **`ips`** | Kecepatan training (*images per second*). `80 samples/s` = GPU L4 memproses 80 potongan baris KTP per detik. | Makin tinggi makin cepat. |
| **`eta`** | Perkiraan sisa waktu hingga seluruh 6 epoch selesai (`jam:menit:detik`). | Anda **tidak wajib** menunggu sampai epoch 6 selesai. |
| **`max_mem_reserved`** | Pemakaian VRAM GPU (`16,2 GB` dari total `22,5 GB` di GPU L4). | Aman selama tidak melebihi kapasitas VRAM GPU. |
| **`eval model::`** | Proses ujian model pada 5.000 baris data validasi (`val_list.txt`) setiap kelipatan 1.000 step (satu per satu gambar, ~3 menit) untuk mengukur akurasi asli dan menyimpan checkpoint `best_accuracy`. | Tunggu sampai `100%` agar `best_accuracy` tersimpan. |

### Kapan Boleh Menghentikan Training Lebih Awal (*Early Stopping*)?
- Setiap **1.000 step**, akan muncul blok log evaluasi validasi (`cur metric, acc: ..., best_model_dict: {acc: ...}`).
- Begitu **`best_accuracy`** pada data validasi sudah mencapai **> 0,97 – 0,98** dan tidak banyak naik lagi (biasanya di sekitar **epoch 2–4**), Anda boleh langsung klik tombol **Stop (⏹)** pada Sel 5, lalu jalankan **Sel 6** dan **Sel 7**!
- Ini menghemat waktu dan *compute units* tanpa mengorbankan kualitas model.

---

## 4. Memasang Model Hasil Training ke Server Rust (Tanpa Ubah Kode Rust)

Setelah `ktp_rec.onnx` dan `ktp_dict.txt` terunduh ke folder `Downloads`:

1. **Uji dulu sebelum mengganti model lama.** Akurasi validasi di Colab diukur pada data sintetis, jadi belum tentu mencerminkan foto KTP asli. Jalankan model baru dan model lama pada sampel foto KTP Anda secara lokal (misalnya di `docs/data-ktp/`, yang tidak ikut git), lalu bandingkan jumlah field yang terbaca. **Jangan unggah foto KTP asli ke Colab atau ke repo.**
   - Foto KTP asli adalah data pribadi (UU No. 27 Tahun 2022). Pakai **KTP Anda sendiri** atau KTP yang **pemiliknya sudah setuju secara tertulis** untuk keperluan pengujian ini.
   - Simpan hanya di mesin lokal, jangan dibagikan (termasuk hasil OCR-nya), dan **hapus setelah pengujian selesai**.
   - Menyebarluaskan data kependudukan tanpa hak diancam pidana (UU No. 24 Tahun 2013, Pasal 95A). Rincian ada di [SECURITY.md](../SECURITY.md#kepatuhan-uu-pelindungan-data-pribadi-uu-no-27-tahun-2022).
2. Bila hasilnya lebih baik, salin kedua file ke folder `models/` di root proyek:
   ```text
   models/
   ├── ktp_rec.onnx
   └── ktp_dict.txt
   ```
3. Docker Compose sudah me-mount kedua file itu ke container (`docker-compose.yml`, bagian `volumes`), jadi cukup restart container (**tidak perlu `--build`**):
   ```powershell
   docker compose up -d --force-recreate
   ```
   Untuk image tanpa compose, build ulang (`docker compose up -d --build`) karena model ikut disalin ke dalam image.
4. Cek `GET /api/v1/ready` (harus `"modelLoaded": true`), lalu uji lewat Swagger UI (`http://localhost:8081/swagger-ui/`) atau PowerShell:
   ```powershell
   curl.exe -X POST http://localhost:8081/api/v1/ocr/ktp -H "X-API-Key: <key>" -F "image=@path\to\ktp.jpg"
   ```

---

## 5. Jangan Lupa Setelah Selesai di Colab!

Klik **Runtime → Disconnect and delete runtime** agar *compute units* Anda berhenti terpakai saat tidak ada proses training.

---

## 6. Troubleshooting Umum di Google Colab

| Masalah | Penyebab | Solusi |
|---|---|---|
| `ModuleNotFoundError: No module named 'paddle'` | `pip install paddlepaddle-gpu` dari PyPI default gagal di CUDA 12. | Gunakan index resmi: `!pip install paddlepaddle-gpu==3.0.0 -i https://www.paddlepaddle.org.cn/packages/stable/cu126/`. |
| `Failed building wheel for onnx` di Python 3.13 | `paddle2onnx` menarik `onnx` versi lama tanpa wheel Python 3.13. | Install `"onnx>=1.17"` dulu, lalu `!pip install --no-deps paddle2onnx`. |
| `AssertionError: Font tidak ditemukan` di Sel 3 | Paket font belum terpasang. | Jalankan ulang Sel 3 (sel ini memasang `fonts-dejavu-core`, `fonts-dejavu-extra`, `fonts-liberation`, `fonts-croscore`, `fonts-roboto-unhinted`, dan `fonts-ocr-a` lewat `apt-get`). |
| `Folder PaddleOCR hilang (runtime di-reset?)` di Sel 5 | Runtime Colab di-reset setelah Sel 2, sehingga `/content/PaddleOCR` hilang. | Jalankan ulang Sel 1 dan Sel 2. Dataset di Sel 3 juga ikut hilang bila runtime dihapus. |
| `The /content/output/ktp_rec/latest.pdparams does not exists!` | `Global.checkpoints` dipasang pada run pertama. | Hapus baris `Global.checkpoints`; pakai hanya untuk melanjutkan training yang terputus. |
| `all input arrays must have the same shape` saat `eval model::` | Batch evaluasi lebih dari 1. Saat evaluasi, baris panjang tidak dipersempit ke 320 px sehingga lebar gambar dalam satu batch berbeda. | Jangan set `Eval.loader.batch_size_per_card`; biarkan bawaan config (1). |
| Generator di Sel 3 lambat (T4 / CPU sedikit) | Pembuatan gambar memakai semua CPU; runtime T4 hanya punya 2 CPU. | Turunkan `NUM_TRAIN` ke 40000 dan `Global.epoch_num` di Sel 5 ke 10. |
| `[E] Error during installation: ... No module named pip` dan `Constant folding pass failed` di Sel 6 | Polygraphy (dipakai `paddle2onnx`) mencoba memasang `onnxruntime`/`onnx_graphsurgeon` untuk optimasi tambahan, tetapi lingkungan `uvx` tidak punya `pip`. | Aman diabaikan: optimasi dilewati, model tetap tersimpan dan lolos cek `ONNX OK!`. |
| Chrome memblokir download file ke-2 di Sel 7 | Browser memblokir *multiple automatic downloads*. | Klik **Allow** di pojok kanan atas address bar, atau unduh manual lewat ikon folder **📁 (Files)** di sidebar kiri Colab. |

---

## 7. Catatan Run Training v3 (22 Desember 2026)

Model `models/ktp_rec.onnx` yang sekarang dipakai berasal dari run ini. Angka di bawah diambil dari log Colab run tersebut.

### Alur Proses

```mermaid
flowchart LR
    A["Sel 1–2<br/>Install Paddle GPU,<br/>clone PaddleOCR"] --> B["Sel 3<br/>Generator sintetis<br/>100.000 latih + 5.000 validasi"]
    B --> C["Sel 4<br/>Bobot awal<br/>latin_PP-OCRv5_mobile_rec"]
    C --> D["Sel 5<br/>Fine-tuning 6 epoch<br/>evaluasi tiap 1.000 step"]
    D -->|"acc validasi terbaik"| E["best_accuracy"]
    E --> F["Sel 6<br/>Export inference<br/>→ paddle2onnx (opset 14)"]
    F --> G["Sel 7<br/>Unduh ktp_rec.onnx<br/>+ ktp_dict.txt"]
    G --> H["Uji lokal vs model lama<br/>→ models/"]
```

1. **Data (Sel 3):** generator menggambar setiap baris teks KTP di atas latar kartu, lalu memberinya augmentasi foto (perspektif, silau, blur, resolusi rendah, JPEG) dan pra-proses yang sama dengan API. Setiap sampel memakai seed sendiri, sehingga dataset bisa dibuat ulang persis sama. Font yang terdeteksi: 4 regular, 4 bold, 3 mono, 4 OCR-A, 5 condensed. Gambar dibuat paralel di 12 CPU.
2. **Fine-tuning (Sel 5):** bobot awal PP-OCRv5 Latin dilatih ulang dengan `max_text_length` 40 dan learning rate 0,0003 (warmup 1 epoch, lalu turun mengikuti kurva cosine). Setiap 1.000 step model diuji pada 5.000 baris validasi; bobot dengan akurasi tertinggi disimpan sebagai `best_accuracy`.
3. **Export (Sel 6–7):** `best_accuracy` diekspor ke format inference Paddle, dikonversi ke ONNX, lalu dicek bisa dimuat `onnxruntime`. Kamus karakter (836 karakter) tidak berubah dari model sebelumnya.

### Durasi (GPU NVIDIA L4)

| Tahap | Waktu |
|---|---|
| Training Sel 5 (mulai 16:25:48, selesai 18:54:29) | **2 jam 28 menit** |
| └ termasuk 6 kali evaluasi validasi | ~17 menit (2 menit 46 detik – 2 menit 53 detik per evaluasi) |
| └ per epoch (1.086 step, termasuk evaluasi) | ~24–25 menit |
| Export + konversi ONNX (Sel 6) | ~20 detik |
| Sel 1–4 (install, clone, generator, unduh bobot) | tidak tercatat di log; lihat perkiraan di [bagian 2](#2-alur-sel-notebook-train_ktp_colabipynb) |

Kecepatan training sekitar 1,21 detik per step dan ~77 gambar/detik, dengan batch rata-rata ~92 gambar (sampler multi-skala). Total 6.516 step. Memori GPU yang terpakai 16,3 GB dari 22,5 GB. Dengan tarif L4 sekitar 2,7 *compute unit*/jam, training ini memakan kira-kira 7 *compute unit*.

### Akurasi Validasi per Evaluasi

| Step | Epoch | `acc` (baris benar persis) | `norm_edit_dis` | Catatan |
|---|---|---|---|---|
| 1.000 | 1 | 0,9656 | 0,9960 | akhir warmup |
| 2.000 | 2 | 0,9556 | 0,9940 | turun sementara saat learning rate di puncak |
| 3.000 | 3 | 0,9756 | 0,9970 | |
| 4.000 | 4 | 0,9748 | 0,9971 | |
| 5.000 | 5 | 0,9788 | 0,9974 | |
| 6.000 | 6 | **0,9822** | **0,9979** | **terbaik, dipakai sebagai model** |

Sekitar 1–2% baris validasi adalah string acak berisi huruf `I` (i besar) dan `l` (L kecil), yang di font bergaya Arial hampir tidak bisa dibedakan. Jadi akurasi validasi tidak akan mendekati 1,0; angka ~0,98 sudah mendekati batas atasnya.

### Perbandingan dengan Model Sebelumnya

Diuji lokal dengan `onnxruntime` pada 1.000 baris sintetis baru (seed berbeda dari training, memakai font Arial asli Windows yang tidak dipakai saat training):

| Kategori | Jumlah baris | Model lama | Model v3 |
|---|---|---|---|
| NIK | 132 | 95,5% | **99,2%** |
| Tanggal | 97 | 92,8% | **100%** |
| Teks KTP lainnya | 719 | 90,1% | **97,8%** |
| String acak | 52 | 57,7% | 75,0% |
| **Total** | 1.000 | 89,4% | **97,0%** |

Data uji ini berasal dari generator yang sama dengan data latih model v3, jadi perbandingannya cenderung menguntungkan model v3. Pengujian pada foto KTP asli masih perlu dilakukan (lihat [docs/roadmap.md](../docs/roadmap.md)).

