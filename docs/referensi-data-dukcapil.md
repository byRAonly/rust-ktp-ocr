# 📚 Referensi Data Kependudukan

Parser e-KTP mencocokkan hasil OCR ke daftar nilai baku administrasi kependudukan. Daftar itu diambil dari peraturan berikut:

- **Peraturan Menteri Dalam Negeri Nomor 6 Tahun 2026** tentang Perubahan atas Peraturan Menteri Dalam Negeri Nomor 109 Tahun 2019 tentang Formulir dan Buku yang Digunakan dalam Administrasi Kependudukan.
- Sumber resmi: [JDIH BPK — peraturan.bpk.go.id/Details/357691](https://peraturan.bpk.go.id/Details/357691/permendagri-no-6-tahun-2026-perubahan-atas-peraturan-menteri-dalam-negeri-nomor)
- Bagian yang dipakai: Lampiran, formulir biodata penduduk **F-1.01** (petunjuk pengisian kode golongan darah, agama, status perkawinan, dan jenis pekerjaan).

Peraturan perundang-undangan tidak dilindungi hak cipta (UU No. 28 Tahun 2014 Pasal 42), sehingga daftar kode di bawah boleh dikutip. Berkas PDF peraturan tidak disertakan di repo ini; unduh dari tautan resmi di atas.

> Pasal 20A peraturan ini memberi waktu paling lambat 1 tahun sejak diundangkan untuk menyesuaikan formulir. KTP-el yang terbit sebelumnya tetap berlaku, jadi parser juga menerima nilai lama yang tercetak di kartu (ditandai *lama* di bawah).

Daftar ini dipakai di [`src/services/ktp_parser.rs`](../src/services/ktp_parser.rs) (`RELIGIONS`, `MARITAL_STATUSES`, `OCCUPATIONS`), [`src/services/nik.rs`](../src/services/nik.rs) (`PROVINCES`), dan generator data latih di [`training/train_ktp_colab.ipynb`](../training/train_ktp_colab.ipynb) (Sel 3).

---

## Status Perkawinan

| Kode | Nilai | Keluaran parser |
| :--- | :--- | :--- |
| 1 | Belum Kawin | `BELUM KAWIN` |
| 2 | Kawin Tercatat | `KAWIN TERCATAT` |
| 3 | Kawin Belum Tercatat | `KAWIN BELUM TERCATAT` |
| 4 | Cerai Hidup Tercatat | `CERAI HIDUP TERCATAT` |
| 5 | Cerai Hidup Belum Tercatat | `CERAI HIDUP BELUM TERCATAT` |
| 6 | Cerai Mati | `CERAI MATI` |
| *lama* | Kawin | `KAWIN` |
| *lama* | Cerai Hidup | `CERAI HIDUP` |

Parser tidak menebak "tercatat"/"belum tercatat" bila kata itu tidak terbaca di kartu: kartu yang hanya menulis `KAWIN` tetap dikeluarkan sebagai `KAWIN`.

## Agama

| Kode | Formulir | Keluaran parser |
| :--- | :--- | :--- |
| 1 | Islam | `ISLAM` |
| 2 | Kristen | `KRISTEN` |
| 3 | Katholik | `KATOLIK` |
| 4 | Hindu | `HINDU` |
| 5 | Budha | `BUDDHA` |
| 6 | Kong Hu Cu | `KHONGHUCU` |
| 7 | Lainnya (khusus orang asing) | teks apa adanya |

Penghayat kepercayaan dicatat di kolom terpisah (*Nama Organisasi Kepercayaan terhadap Tuhan YME*); di kartu tercetak sebagai `KEPERCAYAAN TERHADAP TUHAN YME`, dan parser mengenalinya. Ejaan keluaran (`KATOLIK`, `BUDDHA`, `KHONGHUCU`) tidak diubah agar kontrak respons API tetap sama; ejaan formulir juga dikenali sebagai masukan.

## Golongan Darah

`A`, `B`, `AB`, `O`, `A+`, `A-`, `B+`, `B-`, `AB+`, `AB-`, `O+`, `O-`, dan `Tidak Tahu` (tercetak `-` di kartu). Angka `0` hasil salah baca diubah menjadi `O`.

## Jenis Pekerjaan

Pencocokan bersifat fuzzy: salah baca ringan (mis. `TUKANG GlGI`) dikoreksi ke nilai terdekat, sedangkan teks yang tidak mirip nilai mana pun dikeluarkan apa adanya.

| Kode | Pekerjaan | Kode | Pekerjaan | Kode | Pekerjaan |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | Belum/Tidak Bekerja | 37 | Tabib | 73 | Bidan |
| 2 | Mengurus Rumah Tangga | 38 | Paraji | 74 | Perawat |
| 3 | Pelajar/Mahasiswa | 39 | Perancang Busana | 75 | Apoteker |
| 4 | Pensiunan | 40 | Penerjemah | 76 | Psikiater/Psikolog |
| 5 | Aparatur Sipil Negara (ASN) | 41 | Imam Masjid | 77 | Penyiar Televisi |
| 6 | Tentara Nasional Indonesia (TNI) | 42 | Pendeta | 78 | Penyiar Radio |
| 7 | Kepolisian RI (POLRI) | 43 | Pastor | 79 | Pelaut |
| 8 | Perdagangan | 44 | Wartawan | 80 | Peneliti |
| 9 | Petani/Pekebun | 45 | Ustadz/Mubaligh | 81 | Sopir |
| 10 | Peternak | 46 | Juru Masak | 82 | Pialang |
| 11 | Nelayan/Perikanan | 47 | Promotor Acara | 83 | Paranormal |
| 12 | Industri | 48 | Anggota DPR-RI | 84 | Pedagang |
| 13 | Konstruksi | 49 | Anggota DPD | 85 | Perangkat Desa |
| 14 | Transportasi | 50 | Anggota BPK | 86 | Kepala Desa |
| 15 | Karyawan Swasta | 51 | Presiden | 87 | Biarawati |
| 16 | Karyawan BUMN | 52 | Wakil Presiden | 88 | Wiraswasta |
| 17 | Karyawan BUMD | 53 | Anggota Mahkamah Konstitusi | 89 | Anggota Lembaga Tinggi Lainnya |
| 18 | Karyawan Honorer | 54 | Anggota Kabinet/Kementerian | 90 | Artis |
| 19 | Buruh Harian Lepas | 55 | Duta Besar/Kepala Perwakilan | 91 | Atlet |
| 20 | Buruh Tani/Perkebunan | 56 | Gubernur | 92 | Chef |
| 21 | Buruh Nelayan/Perikanan | 57 | Wakil Gubernur | 93 | Manajer |
| 22 | Buruh Peternakan | 58 | Bupati | 94 | Tenaga Tata Usaha |
| 23 | Pembantu Rumah Tangga | 59 | Wakil Bupati | 95 | Operator |
| 24 | Tukang Cukur | 60 | Walikota | 96 | Pekerja Pengolahan, Kerajinan |
| 25 | Tukang Listrik | 61 | Wakil Walikota | 97 | Teknisi |
| 26 | Tukang Batu | 62 | Anggota DPRD Provinsi | 98 | Asisten Ahli |
| 27 | Tukang Kayu | 63 | Anggota DPRD Kab/Kota | 99 | Lainnya |
| 28 | Tukang Sol Sepatu | 64 | Dosen | 100 | Gembala |
| 29 | Tukang Las/Pandai Besi | 65 | Guru | 101 | Uskup |
| 30 | Tukang Jahit | 66 | Pilot | 102 | Biarawan |
| 31 | Tukang Gigi | 67 | Pengacara | 103 | Pandita |
| 32 | Penata Rias | 68 | Notaris | 104 | Pinandita |
| 33 | Penata Busana | 69 | Arsitek | 105 | Bhikkhu |
| 34 | Penata Rambut | 70 | Akuntan | 106 | Xueshi |
| 35 | Mekanik | 71 | Konsultan | 107 | Wenshi |
| 36 | Seniman | 72 | Dokter | 108 | Jiaosheng |

Nilai lama yang tetap dikenali: `PEGAWAI NEGERI SIPIL` / `PEGAWAI NEGERI SIPIL (PNS)` (kini kode 5, ASN), `TENTARA NASIONAL INDONESIA`, `KEPOLISIAN RI`, `ANGGOTA DPRD KABUPATEN/KOTA`, `WIRAUSAHA`. Parser mengeluarkan nilai sesuai yang tercetak di kartu, tidak mengubah nilai lama menjadi nama baru.

## Kode Provinsi (2 digit pertama NIK)

Tabel 38 provinsi di `src/services/nik.rs` mengikuti kode wilayah Kemendagri, termasuk provinsi hasil pemekaran Papua (93 Papua Selatan, 94 Papua Tengah, 95 Papua Pegunungan, 96 Papua Barat Daya). Permendagri 6/2026 mengatur formulir, bukan kode wilayah, jadi tabel ini tidak berubah.

---

## Memperbarui daftar

Bila terbit peraturan baru, perbarui konstanta di kode, tabel di dokumen ini, dan test `test_occupations_permendagri_2026_and_legacy` / `test_marital_status_permendagri_2026` di `ktp_parser.rs`, lalu cantumkan sumbernya di bagian atas dokumen ini.
