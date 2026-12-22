use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Data hasil ekstraksi OCR dari e-KTP Indonesia.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct KtpData {
    #[schema(example = "3171010101900001")]
    pub id_number: Option<String>,
    #[schema(example = "JOHN DOE")]
    pub name: Option<String>,
    #[schema(example = "O")]
    pub blood_type: Option<String>,
    #[schema(example = "ISLAM")]
    pub religion: Option<String>,
    #[schema(example = "LAKI-LAKI")]
    pub gender: Option<String>,
    #[schema(example = "JAKARTA, 01-01-1990")]
    pub birth_place_birthday: Option<String>,
    #[schema(example = "PROVINSI DKI JAKARTA")]
    pub province: Option<String>,
    #[schema(example = "KOTA JAKARTA PUSAT")]
    pub city: Option<String>,
    #[schema(example = "GAMBIR")]
    pub district: Option<String>,
    #[schema(example = "GAMBIR")]
    pub village: Option<String>,
    #[schema(example = "001/002")]
    pub rtrw: Option<String>,
    #[schema(example = "JL MERDEKA NO 10")]
    pub address: Option<String>,
    #[schema(example = "KARYAWAN SWASTA")]
    pub occupation: Option<String>,
    #[schema(example = "SEUMUR HIDUP")]
    pub expiry_date: Option<String>,
    #[schema(example = "WNI")]
    pub nationality: Option<String>,
    #[schema(example = "BELUM KAWIN")]
    pub marital_status: Option<String>,
    #[schema(example = "JAKARTA")]
    pub place_of_birth: Option<String>,
    #[schema(example = "01-01-1990")]
    pub birthday: Option<String>,
    #[schema(example = "15-09-2022")]
    pub issue_date: Option<String>,
    #[schema(example = "JAKARTA PUSAT")]
    pub place_of_issue: Option<String>,
}

impl KtpData {
    pub const FIELD_COUNT: usize = 20;

    /// Semua field beserta namanya di JSON (camelCase).
    pub fn fields(&self) -> [(&'static str, Option<&str>); Self::FIELD_COUNT] {
        [
            ("idNumber", self.id_number.as_deref()),
            ("name", self.name.as_deref()),
            ("bloodType", self.blood_type.as_deref()),
            ("religion", self.religion.as_deref()),
            ("gender", self.gender.as_deref()),
            ("birthPlaceBirthday", self.birth_place_birthday.as_deref()),
            ("province", self.province.as_deref()),
            ("city", self.city.as_deref()),
            ("district", self.district.as_deref()),
            ("village", self.village.as_deref()),
            ("rtrw", self.rtrw.as_deref()),
            ("address", self.address.as_deref()),
            ("occupation", self.occupation.as_deref()),
            ("expiryDate", self.expiry_date.as_deref()),
            ("nationality", self.nationality.as_deref()),
            ("maritalStatus", self.marital_status.as_deref()),
            ("placeOfBirth", self.place_of_birth.as_deref()),
            ("birthday", self.birthday.as_deref()),
            ("issueDate", self.issue_date.as_deref()),
            ("placeOfIssue", self.place_of_issue.as_deref()),
        ]
    }

    /// Jumlah field yang terisi.
    pub fn fields_found(&self) -> usize {
        self.fields().iter().filter(|(_, v)| v.is_some()).count()
    }

    /// Mengembalikan `true` jika tidak ada satupun field KTP yang berhasil diekstrak.
    pub fn is_empty(&self) -> bool {
        self.fields_found() == 0
    }
}

/// Hasil dekode NIK 16 digit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NikInfo {
    /// `true` bila panjang, kode wilayah, nomor urut, dan tanggal lahir di NIK masuk akal. Ini hanya cek struktur,
    /// BUKAN bukti NIK terdaftar di database Dukcapil.
    pub valid: bool,
    #[schema(example = "31")]
    pub province_code: Option<String>,
    #[schema(example = "DKI JAKARTA")]
    pub province: Option<String>,
    /// Kode kabupaten/kota (4 digit pertama).
    #[schema(example = "3171")]
    pub regency_code: Option<String>,
    /// Kode kecamatan (6 digit pertama).
    #[schema(example = "317101")]
    pub district_code: Option<String>,
    #[schema(example = "01-01-1990")]
    pub birth_date: Option<String>,
    #[schema(example = "LAKI-LAKI")]
    pub gender: Option<String>,
    #[schema(example = "0001")]
    pub serial_number: Option<String>,
    /// Alasan NIK tidak valid (kosong bila valid).
    pub errors: Vec<String>,
}

/// Hasil cek silang isi NIK dengan field lain di kartu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CrossCheck {
    #[schema(example = "birthday")]
    pub check: String,
    /// `ok` (cocok), `warn` (tidak cocok / NIK tidak valid), `skip` (tidak bisa dibandingkan)
    #[schema(example = "ok")]
    pub status: String,
    #[schema(example = "Cocok: 01-01-1990")]
    pub message: String,
}

/// Informasi tambahan hasil OCR: keyakinan, dekode NIK, cek silang, dan peringatan.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OcrMeta {
    /// Lama pemrosesan (validasi + OCR + parsing) dalam milidetik.
    #[schema(example = 2140)]
    pub elapsed_ms: u64,
    /// Lebar gambar asli setelah rotasi EXIF.
    #[schema(example = 1280)]
    pub image_width: u32,
    #[schema(example = 806)]
    pub image_height: u32,
    /// Jumlah field `data` yang terisi.
    #[schema(example = 20)]
    pub fields_found: usize,
    /// Skor keyakinan OCR (0–1) per field, dari baris teks tempat nilainya ditemukan.
    #[schema(value_type = Object, example = json!({"idNumber": 0.98, "name": 0.95}))]
    pub confidence: BTreeMap<String, f32>,
    /// Field yang tidak terbaca di kartu sehingga diisi dari NIK (`birthday`, `gender`).
    pub derived_from_nik: Vec<String>,
    pub nik_info: NikInfo,
    pub checks: Vec<CrossCheck>,
    /// Peringatan untuk pengecekan manual (resolusi rendah, NIK tidak valid, data tidak cocok, ...).
    pub warnings: Vec<String>,
}

/// Response standar untuk endpoint OCR KTP.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct KtpOcrResponse {
    /// OCR Status Code (SUCCESS, IMAGE_INVALID_FORMAT, IMAGE_INVALID_SIZE, OCR_NO_RESULT, OCR_TIMEOUT,
    /// SERVER_BUSY, UNAUTHORIZED, RATE_LIMITED, INTERNAL_ERROR)
    #[schema(example = "SUCCESS")]
    pub code: String,
    /// Unique request ID (maksimal 64 karakter)
    #[schema(example = "550e8400e29b41d4a716446655440000")]
    pub transaction_id: String,
    /// Penjelasan status code
    #[schema(example = "OK")]
    pub message: String,
    /// Hasil ekstraksi data KTP (null jika gagal)
    pub data: Option<KtpData>,
    /// Informasi tambahan / pesan exception
    pub extra: Option<String>,
    /// Keyakinan, dekode NIK, cek silang & peringatan (hanya pada `SUCCESS`)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<OcrMeta>,
}

impl KtpOcrResponse {
    /// Respons gagal dengan `data` & `meta` kosong.
    pub fn error(code: &str, transaction_id: String, message: &str, extra: Option<String>) -> Self {
        Self {
            code: code.to_string(),
            transaction_id,
            message: message.to_string(),
            data: None,
            extra,
            meta: None,
        }
    }
}

/// Skema dokumentasi Swagger untuk multipart upload gambar KTP.
#[allow(dead_code)]
#[derive(ToSchema)]
pub struct KtpUploadForm {
    /// File gambar KTP (JPEG/JPG/PNG, ukuran < 15 MB, dimensi 100x100 sampai 4096x4096)
    #[schema(value_type = String, format = Binary)]
    pub image: Vec<u8>,
}
