//! Dekode & validasi NIK (Nomor Induk Kependudukan) 16 digit.
//!
//! Struktur: `PP KK CC DD MM YY NNNN`
//! - `PP` kode provinsi, `KK` kabupaten/kota, `CC` kecamatan (kode wilayah Kemendagri)
//! - `DD` tanggal lahir; perempuan ditambah 40 (41–71)
//! - `MM`, `YY` bulan & 2 digit tahun lahir
//! - `NNNN` nomor urut (0001–9999)
//!
//! Hanya kode provinsi yang diterjemahkan ke nama; kode kab/kota & kecamatan dikembalikan apa adanya.

use chrono::{Datelike, NaiveDate};

use crate::models::ocr::NikInfo;

pub const PROVINCES: &[(&str, &str)] = &[
    ("11", "ACEH"),
    ("12", "SUMATERA UTARA"),
    ("13", "SUMATERA BARAT"),
    ("14", "RIAU"),
    ("15", "JAMBI"),
    ("16", "SUMATERA SELATAN"),
    ("17", "BENGKULU"),
    ("18", "LAMPUNG"),
    ("19", "KEPULAUAN BANGKA BELITUNG"),
    ("21", "KEPULAUAN RIAU"),
    ("31", "DKI JAKARTA"),
    ("32", "JAWA BARAT"),
    ("33", "JAWA TENGAH"),
    ("34", "DI YOGYAKARTA"),
    ("35", "JAWA TIMUR"),
    ("36", "BANTEN"),
    ("51", "BALI"),
    ("52", "NUSA TENGGARA BARAT"),
    ("53", "NUSA TENGGARA TIMUR"),
    ("61", "KALIMANTAN BARAT"),
    ("62", "KALIMANTAN TENGAH"),
    ("63", "KALIMANTAN SELATAN"),
    ("64", "KALIMANTAN TIMUR"),
    ("65", "KALIMANTAN UTARA"),
    ("71", "SULAWESI UTARA"),
    ("72", "SULAWESI TENGAH"),
    ("73", "SULAWESI SELATAN"),
    ("74", "SULAWESI TENGGARA"),
    ("75", "GORONTALO"),
    ("76", "SULAWESI BARAT"),
    ("81", "MALUKU"),
    ("82", "MALUKU UTARA"),
    ("91", "PAPUA"),
    ("92", "PAPUA BARAT"),
    ("93", "PAPUA SELATAN"),
    ("94", "PAPUA TENGAH"),
    ("95", "PAPUA PEGUNUNGAN"),
    ("96", "PAPUA BARAT DAYA"),
];

pub fn province_name(code: &str) -> Option<&'static str> {
    PROVINCES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, name)| *name)
}

/// Nama provinsi versi panjang yang tercetak di sebagian KTP -> nama baku di tabel `PROVINCES`.
pub const PROVINCE_ALIASES: &[(&str, &str)] = &[
    ("DAERAH KHUSUS IBUKOTA JAKARTA", "DKI JAKARTA"),
    ("DAERAH ISTIMEWA YOGYAKARTA", "DI YOGYAKARTA"),
    ("NANGGROE ACEH DARUSSALAM", "ACEH"),
    ("DAERAH ISTIMEWA ACEH", "ACEH"),
    ("BANGKA BELITUNG", "KEPULAUAN BANGKA BELITUNG"),
];

/// Semua nama provinsi yang mungkin tercetak di kartu (baku + alias), untuk pencocokan fuzzy.
pub fn province_choices() -> Vec<&'static str> {
    PROVINCES
        .iter()
        .map(|(_, name)| *name)
        .chain(PROVINCE_ALIASES.iter().map(|(alias, _)| *alias))
        .collect()
}

/// Nama provinsi baku dari teks kartu (`"PROVINSI DAERAH ISTIMEWA YOGYAKARTA"` -> `"DI YOGYAKARTA"`).
pub fn canonical_province(card_value: &str) -> Option<&'static str> {
    let compacted = crate::services::fuzzy::compact(card_value);
    let name = compacted.strip_prefix("PROVINSI").unwrap_or(&compacted);
    let same = |candidate: &str| crate::services::fuzzy::compact(candidate) == name;
    PROVINCES
        .iter()
        .find(|(_, n)| same(n))
        .map(|(_, n)| *n)
        .or_else(|| {
            PROVINCE_ALIASES
                .iter()
                .find(|(alias, _)| same(alias))
                .map(|(_, n)| *n)
        })
}

/// Pecah NIK menjadi komponennya, relatif terhadap tanggal `today`.
/// `valid` = false bila panjang, kode wilayah, nomor urut, atau tanggal lahir tidak masuk akal.
pub fn decode_with_today(nik: Option<&str>, today: NaiveDate) -> NikInfo {
    let mut info = NikInfo::default();
    let Some(nik) = nik.filter(|n| !n.is_empty()) else {
        info.errors.push("NIK tidak terbaca.".to_string());
        return info;
    };
    if nik.len() != 16 || !nik.bytes().all(|b| b.is_ascii_digit()) {
        info.errors.push(format!(
            "NIK harus 16 digit angka (terbaca {} karakter).",
            nik.chars().count()
        ));
        return info;
    }

    let prov = &nik[0..2];
    info.province_code = Some(prov.to_string());
    info.province = province_name(prov).map(str::to_string);
    info.regency_code = Some(nik[0..4].to_string());
    info.district_code = Some(nik[0..6].to_string());
    info.serial_number = Some(nik[12..16].to_string());

    if info.province.is_none() {
        info.errors
            .push(format!("Kode provinsi {prov} tidak dikenal."));
    }
    if &nik[2..4] == "00" || &nik[4..6] == "00" {
        info.errors
            .push("Kode kabupaten/kota atau kecamatan 00 tidak valid.".to_string());
    }
    if &nik[12..16] == "0000" {
        info.errors.push("Nomor urut 0000 tidak valid.".to_string());
    }

    // Aman: sudah dipastikan semua digit ASCII.
    let mut day: u32 = nik[6..8].parse().unwrap_or(0);
    let month: u32 = nik[8..10].parse().unwrap_or(0);
    let yy: i32 = nik[10..12].parse().unwrap_or(0);
    let mut gender = "LAKI-LAKI";
    if day > 40 {
        gender = "PEREMPUAN";
        day -= 40;
    }
    let year = if 2000 + yy <= today.year() {
        2000 + yy
    } else {
        1900 + yy
    };
    match NaiveDate::from_ymd_opt(year, month, day).filter(|d| *d <= today) {
        Some(born) => {
            info.birth_date = Some(born.format("%d-%m-%Y").to_string());
            info.gender = Some(gender.to_string());
        }
        None => info.errors.push(format!(
            "Bagian tanggal lahir NIK ({}) bukan tanggal yang valid.",
            &nik[6..12]
        )),
    }

    info.valid = info.errors.is_empty();
    info
}

pub fn decode(nik: Option<&str>) -> NikInfo {
    decode_with_today(nik, chrono::Local::now().date_naive())
}

/// NIK dianggap sah secara struktur (dipakai untuk memilih potongan 16 digit terbaik dari teks OCR).
pub fn is_valid(nik: &str) -> bool {
    decode(Some(nik)).valid
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 22).unwrap()
    }

    #[test]
    fn decodes_male_nik() {
        let info = decode_with_today(Some("3171010101900001"), today());
        assert!(info.valid, "{:?}", info.errors);
        assert_eq!(info.province.as_deref(), Some("DKI JAKARTA"));
        assert_eq!(info.regency_code.as_deref(), Some("3171"));
        assert_eq!(info.district_code.as_deref(), Some("317101"));
        assert_eq!(info.birth_date.as_deref(), Some("01-01-1990"));
        assert_eq!(info.gender.as_deref(), Some("LAKI-LAKI"));
        assert_eq!(info.serial_number.as_deref(), Some("0001"));
    }

    #[test]
    fn decodes_female_nik_and_recent_year() {
        let info = decode_with_today(Some("3273015506050003"), today());
        assert!(info.valid, "{:?}", info.errors);
        assert_eq!(info.birth_date.as_deref(), Some("15-06-2005"));
        assert_eq!(info.gender.as_deref(), Some("PEREMPUAN"));
    }

    #[test]
    fn year_after_today_means_previous_century() {
        let info = decode_with_today(Some("3273011506300003"), today());
        assert_eq!(info.birth_date.as_deref(), Some("15-06-1930"));
    }

    #[test]
    fn canonical_province_handles_prefix_and_aliases() {
        assert_eq!(
            canonical_province("PROVINSI JAWA BARAT"),
            Some("JAWA BARAT")
        );
        assert_eq!(
            canonical_province("PROVINSI DAERAH ISTIMEWA YOGYAKARTA"),
            Some("DI YOGYAKARTA")
        );
        assert_eq!(canonical_province("DKI JAKARTA"), Some("DKI JAKARTA"));
        assert_eq!(canonical_province("PROVINSI ATLANTIS"), None);
    }

    #[test]
    fn rejects_bad_structure() {
        assert!(!decode_with_today(None, today()).valid);
        assert!(!decode_with_today(Some("12345"), today()).valid);
        assert!(!decode_with_today(Some("31710101019A0001"), today()).valid);
        // provinsi 99 tidak ada
        assert!(!decode_with_today(Some("9971010101900001"), today()).valid);
        // 31 Februari
        assert!(!decode_with_today(Some("3171013102900001"), today()).valid);
        // nomor urut 0000
        assert!(!decode_with_today(Some("3171010101900000"), today()).valid);
        // kecamatan 00
        assert!(!decode_with_today(Some("3171000101900001"), today()).valid);
    }
}
