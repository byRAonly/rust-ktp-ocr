//! Cek silang NIK dengan isi kartu, dan peringatan untuk pengecekan manual.

use crate::models::ocr::{CrossCheck, KtpData, NikInfo};
use crate::services::nik;

/// Di bawah lebar ini (px) teks KTP terlalu kecil untuk dibaca akurat.
pub const LOW_RES_WIDTH: u32 = 600;
/// Bila field yang terbaca kurang dari ini, kemungkinan besar foto bermasalah.
const MIN_EXPECTED_FIELDS: usize = 10;

fn check(name: &str, status: &str, message: String) -> CrossCheck {
    CrossCheck {
        check: name.to_string(),
        status: status.to_string(),
        message,
    }
}

fn compare(
    name: &str,
    from_nik: Option<&str>,
    on_card: Option<&str>,
    card_is_derived: bool,
) -> CrossCheck {
    match (from_nik, on_card) {
        (Some(n), Some(_)) if card_is_derived => check(
            name,
            "skip",
            format!("Tidak terbaca di kartu; nilai diisi dari NIK ({n})."),
        ),
        (Some(n), Some(c)) if n == c => check(name, "ok", format!("Cocok: {c}")),
        (Some(n), Some(c)) => check(
            name,
            "warn",
            format!("NIK menunjukkan {n}, kartu terbaca {c}."),
        ),
        (Some(n), None) => check(
            name,
            "skip",
            format!("Nilai di kartu tidak terbaca. Menurut NIK: {n}."),
        ),
        (None, _) => check(
            name,
            "skip",
            "Tidak bisa dibandingkan (NIK tidak valid).".to_string(),
        ),
    }
}

/// KTP WNA dicetak dalam bahasa Inggris.
fn normalize_gender(value: &str) -> &str {
    match value {
        "MALE" => "LAKI-LAKI",
        "FEMALE" => "PEREMPUAN",
        other => other,
    }
}

pub fn cross_check(data: &KtpData, info: &NikInfo, derived: &[&str]) -> Vec<CrossCheck> {
    let format_check = if info.valid {
        check(
            "nikFormat",
            "ok",
            "NIK 16 digit dan strukturnya valid.".to_string(),
        )
    } else {
        check("nikFormat", "warn", info.errors.join(" "))
    };

    let card_province = data.province.as_deref().map(|p| {
        nik::canonical_province(p)
            .map(str::to_string)
            .unwrap_or_else(|| p.trim_start_matches("PROVINSI").trim().to_string())
    });

    vec![
        format_check,
        compare(
            "birthday",
            info.birth_date.as_deref(),
            data.birthday.as_deref(),
            derived.contains(&"birthday"),
        ),
        compare(
            "gender",
            info.gender.as_deref(),
            data.gender.as_deref().map(normalize_gender),
            derived.contains(&"gender"),
        ),
        compare(
            "province",
            info.province.as_deref(),
            card_province.as_deref(),
            false,
        ),
    ]
}

pub fn warnings(
    data: &KtpData,
    checks: &[CrossCheck],
    derived: &[&str],
    image_width: u32,
    image_height: u32,
) -> Vec<String> {
    let mut out = Vec::new();
    if image_width < LOW_RES_WIDTH {
        out.push(format!(
            "Resolusi gambar rendah ({image_width}x{image_height} px): banyak field bisa salah baca. \
             Gunakan foto/scan KTP dengan lebar minimal ~1000 px."
        ));
    }
    for c in checks.iter().filter(|c| c.status == "warn") {
        out.push(format!("Cek silang {}: {}", c.check, c.message));
    }
    for field in derived {
        out.push(format!(
            "Field {field} tidak terbaca di kartu; nilainya diisi dari NIK."
        ));
    }
    let found = data.fields_found();
    if found < MIN_EXPECTED_FIELDS {
        out.push(format!(
            "Hanya {found} dari {} field terbaca. Pastikan foto tegak, tidak blur, dan hanya berisi kartu.",
            KtpData::FIELD_COUNT
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::nik::decode_with_today;
    use chrono::NaiveDate;

    fn info(nik: &str) -> NikInfo {
        decode_with_today(Some(nik), NaiveDate::from_ymd_opt(2026, 12, 22).unwrap())
    }

    fn card() -> KtpData {
        KtpData {
            id_number: Some("3171010101900001".into()),
            birthday: Some("01-01-1990".into()),
            gender: Some("LAKI-LAKI".into()),
            province: Some("PROVINSI DKI JAKARTA".into()),
            ..Default::default()
        }
    }

    fn status<'a>(checks: &'a [CrossCheck], name: &str) -> &'a str {
        &checks.iter().find(|c| c.check == name).unwrap().status
    }

    #[test]
    fn all_match() {
        let checks = cross_check(&card(), &info("3171010101900001"), &[]);
        for name in ["nikFormat", "birthday", "gender", "province"] {
            assert_eq!(status(&checks, name), "ok", "{name}: {checks:?}");
        }
    }

    #[test]
    fn mismatch_is_warned() {
        let mut data = card();
        data.gender = Some("PEREMPUAN".into());
        data.province = Some("PROVINSI JAWA BARAT".into());
        let checks = cross_check(&data, &info("3171010101900001"), &[]);
        assert_eq!(status(&checks, "gender"), "warn");
        assert_eq!(status(&checks, "province"), "warn");
        let w = warnings(&data, &checks, &[], 1200, 800);
        assert!(w.iter().any(|m| m.contains("gender")));
    }

    #[test]
    fn derived_fields_are_skipped_not_ok() {
        let checks = cross_check(&card(), &info("3171010101900001"), &["birthday"]);
        assert_eq!(status(&checks, "birthday"), "skip");
    }

    #[test]
    fn english_gender_on_foreigner_card() {
        let mut data = card();
        data.gender = Some("MALE".into());
        let checks = cross_check(&data, &info("3171010101900001"), &[]);
        assert_eq!(status(&checks, "gender"), "ok");
    }

    #[test]
    fn invalid_nik_and_low_resolution_warn() {
        let data = KtpData::default();
        let nik_info = info("12345");
        let checks = cross_check(&data, &nik_info, &[]);
        assert_eq!(status(&checks, "nikFormat"), "warn");
        let w = warnings(&data, &checks, &[], 400, 250);
        assert!(w.iter().any(|m| m.contains("Resolusi gambar rendah")));
        assert!(w.iter().any(|m| m.contains("nikFormat")));
        assert!(w.iter().any(|m| m.contains("field terbaca")));
    }
}
