use std::sync::OnceLock;

use regex::Regex;

use crate::models::ocr::KtpData;
use crate::services::{fuzzy, nik};

// Daftar nilai baku mengikuti Lampiran Permendagri No. 6 Tahun 2026 (formulir biodata F-1.01).
// Sumber & catatan lengkap: docs/referensi-data-dukcapil.md

/// Nilai agama di e-KTP. Ejaan mengikuti yang tercetak di kartu (formulir menulis "Katholik", "Budha",
/// "Kong Hu Cu"; ejaan itu juga dikenali di `parse_religion`).
pub const RELIGIONS: &[&str] = &[
    "ISLAM",
    "KRISTEN",
    "KATOLIK",
    "HINDU",
    "BUDDHA",
    "KHONGHUCU",
    "KEPERCAYAAN TERHADAP TUHAN YME",
];

/// Status perkawinan: 6 kode Permendagri 6/2026, ditambah "KAWIN" & "CERAI HIDUP" yang tercetak
/// di KTP-el terbitan sebelumnya (tetap berlaku).
pub const MARITAL_STATUSES: &[&str] = &[
    "BELUM KAWIN",
    "KAWIN TERCATAT",
    "KAWIN BELUM TERCATAT",
    "CERAI HIDUP TERCATAT",
    "CERAI HIDUP BELUM TERCATAT",
    "CERAI MATI",
    "KAWIN",
    "CERAI HIDUP",
];

/// Jenis pekerjaan: 108 kode Permendagri 6/2026 (komentar = kode di formulir).
pub const OCCUPATIONS: &[&str] = &[
    "BELUM/TIDAK BEKERJA",              // 1
    "MENGURUS RUMAH TANGGA",            // 2
    "PELAJAR/MAHASISWA",                // 3
    "PENSIUNAN",                        // 4
    "APARATUR SIPIL NEGARA (ASN)",      // 5
    "TENTARA NASIONAL INDONESIA (TNI)", // 6
    "KEPOLISIAN RI (POLRI)",            // 7
    "PERDAGANGAN",                      // 8
    "PETANI/PEKEBUN",                   // 9
    "PETERNAK",                         // 10
    "NELAYAN/PERIKANAN",                // 11
    "INDUSTRI",                         // 12
    "KONSTRUKSI",                       // 13
    "TRANSPORTASI",                     // 14
    "KARYAWAN SWASTA",                  // 15
    "KARYAWAN BUMN",                    // 16
    "KARYAWAN BUMD",                    // 17
    "KARYAWAN HONORER",                 // 18
    "BURUH HARIAN LEPAS",               // 19
    "BURUH TANI/PERKEBUNAN",            // 20
    "BURUH NELAYAN/PERIKANAN",          // 21
    "BURUH PETERNAKAN",                 // 22
    "PEMBANTU RUMAH TANGGA",            // 23
    "TUKANG CUKUR",                     // 24
    "TUKANG LISTRIK",                   // 25
    "TUKANG BATU",                      // 26
    "TUKANG KAYU",                      // 27
    "TUKANG SOL SEPATU",                // 28
    "TUKANG LAS/PANDAI BESI",           // 29
    "TUKANG JAHIT",                     // 30
    "TUKANG GIGI",                      // 31
    "PENATA RIAS",                      // 32
    "PENATA BUSANA",                    // 33
    "PENATA RAMBUT",                    // 34
    "MEKANIK",                          // 35
    "SENIMAN",                          // 36
    "TABIB",                            // 37
    "PARAJI",                           // 38
    "PERANCANG BUSANA",                 // 39
    "PENERJEMAH",                       // 40
    "IMAM MASJID",                      // 41
    "PENDETA",                          // 42
    "PASTOR",                           // 43
    "WARTAWAN",                         // 44
    "USTADZ/MUBALIGH",                  // 45
    "JURU MASAK",                       // 46
    "PROMOTOR ACARA",                   // 47
    "ANGGOTA DPR-RI",                   // 48
    "ANGGOTA DPD",                      // 49
    "ANGGOTA BPK",                      // 50
    "PRESIDEN",                         // 51
    "WAKIL PRESIDEN",                   // 52
    "ANGGOTA MAHKAMAH KONSTITUSI",      // 53
    "ANGGOTA KABINET/KEMENTERIAN",      // 54
    "DUTA BESAR/KEPALA PERWAKILAN",     // 55
    "GUBERNUR",                         // 56
    "WAKIL GUBERNUR",                   // 57
    "BUPATI",                           // 58
    "WAKIL BUPATI",                     // 59
    "WALIKOTA",                         // 60
    "WAKIL WALIKOTA",                   // 61
    "ANGGOTA DPRD PROVINSI",            // 62
    "ANGGOTA DPRD KAB/KOTA",            // 63
    "DOSEN",                            // 64
    "GURU",                             // 65
    "PILOT",                            // 66
    "PENGACARA",                        // 67
    "NOTARIS",                          // 68
    "ARSITEK",                          // 69
    "AKUNTAN",                          // 70
    "KONSULTAN",                        // 71
    "DOKTER",                           // 72
    "BIDAN",                            // 73
    "PERAWAT",                          // 74
    "APOTEKER",                         // 75
    "PSIKIATER/PSIKOLOG",               // 76
    "PENYIAR TELEVISI",                 // 77
    "PENYIAR RADIO",                    // 78
    "PELAUT",                           // 79
    "PENELITI",                         // 80
    "SOPIR",                            // 81
    "PIALANG",                          // 82
    "PARANORMAL",                       // 83
    "PEDAGANG",                         // 84
    "PERANGKAT DESA",                   // 85
    "KEPALA DESA",                      // 86
    "BIARAWATI",                        // 87
    "WIRASWASTA",                       // 88
    "ANGGOTA LEMBAGA TINGGI LAINNYA",   // 89
    "ARTIS",                            // 90
    "ATLET",                            // 91
    "CHEF",                             // 92
    "MANAJER",                          // 93
    "TENAGA TATA USAHA",                // 94
    "OPERATOR",                         // 95
    "PEKERJA PENGOLAHAN, KERAJINAN",    // 96
    "TEKNISI",                          // 97
    "ASISTEN AHLI",                     // 98
    "LAINNYA",                          // 99
    "GEMBALA",                          // 100
    "USKUP",                            // 101
    "BIARAWAN",                         // 102
    "PANDITA",                          // 103
    "PINANDITA",                        // 104
    "BHIKKHU",                          // 105
    "XUESHI",                           // 106
    "WENSHI",                           // 107
    "JIAOSHENG",                        // 108
    // Nama lama yang masih tercetak di KTP-el terbitan sebelum perubahan (tetap berlaku):
    "PEGAWAI NEGERI SIPIL",
    "PEGAWAI NEGERI SIPIL (PNS)",
    "TENTARA NASIONAL INDONESIA",
    "KEPOLISIAN RI",
    "ANGGOTA DPRD KABUPATEN/KOTA",
    "WIRAUSAHA",
];

/// Hasil parsing beserta field yang diisi dari NIK karena tidak terbaca di kartu.
#[derive(Debug, Default)]
pub struct ParsedKtp {
    pub data: KtpData,
    /// Nama field (camelCase) yang nilainya diturunkan dari NIK.
    pub derived_from_nik: Vec<&'static str>,
}

const TTL_LABELS: &[&str] = &[
    "TEMPAT/TGL LAHIR",
    "TEMPAT/TGL. LAHIR",
    "TEMPAT/TGLLAHIR",
    "TEMPAT TGL LAHIR",
    "TEMPAT/TGT LAHIR",
    "TEMPAL/TG LAHIR",
    "TGL LAHIR",
    "TGLLAHIR",
    "LAHIR",
];

const GENDER_LABELS: &[&str] = &[
    "JENIS KELAMIN",
    "JENIA KELAMIN",
    "JENIS KELARNIN",
    "JENIS KELEMIN",
    "KELAMIN",
    "KELEMIN",
];

const VILLAGE_LABELS: &[&str] = &[
    "KEL/DESA",
    "KEL / DESA",
    "KEL./DESA",
    "KEVDESA",
    "KELURAHAN",
    "DESA",
];

const MARITAL_LABELS: &[&str] = &[
    "STATUS PERKAWINAN",
    "STATUS PERKAW1NAN",
    "STATUS PERKAMINAN",
    "PERKAWINAN",
    "PERKAWNAN",
    "PERKAMINAN",
];

const EXPIRY_LABELS: &[&str] = &[
    "BERLAKU HINGGA",
    "BERTAKU HINGGA",
    "BERIAKU HINGGA",
    "BERLAKU",
    "BERIAKU",
];

fn re_date() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"([0-9OoIl|!ZzSsGBDQ]{2})\s*[-./ ]?\s*([0-9OoIl|!ZzSsGBDQ]{2})\s*[-./ ]\s*([0-9OoIl|!ZzSsGBDQ]{4})")
            .expect("valid regex")
    })
}

fn re_rtrw() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"([0-9OoIl|!ZzSsGBDQ]{2,3})\s*[/\\|]\s*([0-9OoIl|!ZzSsGBDQ]{2,3})")
            .expect("valid regex")
    })
}

fn re_gol_darah() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:g[o0][il1]|sal)\.?\s*[do0][a-z]{1,4}\s*[:;.\s]+\s*(AB[+-]?|[ABO0][+-]?|-)(?:\s|$)")
            .expect("valid regex")
    })
}

fn re_multispace() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").expect("valid regex"))
}

fn fix_ocr_digits(input: &str) -> String {
    input
        .chars()
        .filter_map(|c| match c {
            '0'..='9' => Some(c),
            'O' | 'o' | 'D' | 'Q' => Some('0'),
            'I' | 'l' | '|' | '!' => Some('1'),
            'Z' | 'z' => Some('2'),
            'S' | 's' => Some('5'),
            'G' => Some('6'),
            'B' => Some('8'),
            'g' | 'q' => Some('9'),
            _ => None,
        })
        .collect()
}

fn is_valid_indonesian_nik(candidate: &str) -> bool {
    nik::is_valid(candidate)
}

fn find_nik_in_digits(digits: &str, fallback: &mut Option<String>) -> Option<String> {
    if digits.len() < 16 {
        return None;
    }
    for start in 0..=(digits.len() - 16) {
        let candidate = &digits[start..start + 16];
        if is_valid_indonesian_nik(candidate) {
            return Some(candidate.to_string());
        }
        if fallback.is_none() {
            *fallback = Some(candidate.to_string());
        }
    }
    None
}

fn extract_nik_from_str(text: &str) -> Option<String> {
    let mut fallback: Option<String> = None;
    for token in text.split_whitespace() {
        let digits = fix_ocr_digits(token);
        if let Some(valid) = find_nik_in_digits(&digits, &mut fallback) {
            return Some(valid);
        }
    }

    let all_digits = fix_ocr_digits(text);
    find_nik_in_digits(&all_digits, &mut fallback).or(fallback)
}

fn clean_value(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim_start_matches(|c: char| {
            matches!(
                c,
                ':' | ';' | '=' | '-' | '.' | ' ' | '|' | '#' | '"' | '\'' | '“' | '”'
            )
        })
        .trim_end_matches(['|', '"', '\'', '“', '”', ' '])
        .trim();
    let collapsed = re_multispace().replace_all(trimmed, " ");
    let result = collapsed.trim();
    if result.is_empty() {
        None
    } else {
        Some(result.to_string())
    }
}

fn extract_after_label<'a>(line: &'a str, patterns: &[&str]) -> Option<&'a str> {
    let upper = line.to_uppercase();
    for pat in patterns {
        if let Some(pos) = upper.find(pat) {
            let byte_end = pos + pat.len();
            if pos <= 12 && line.is_char_boundary(byte_end) {
                return Some(&line[byte_end..]);
            }
        }
    }
    fuzzy_after_label(line, patterns)
}

/// Label pendek (`NIK`, `NAMA`, `AGAMA`) tidak dicocokkan secara fuzzy: terlalu mudah salah tebak.
const FUZZY_LABEL_MIN_LEN: usize = 8;
const FUZZY_LABEL_MIN_SIMILARITY: f32 = 0.8;

/// Cadangan bila tidak ada ejaan label yang persis cocok: bandingkan awal baris (huruf/angka saja) dengan
/// label, toleran terhadap salah baca ringan (`Tempat/Tgl Labir`, `Kewarganegaraam`). Panjang potongan
/// dicoba ±1 huruf karena OCR bisa menambah atau menelan satu huruf label.
fn fuzzy_after_label<'a>(line: &'a str, patterns: &[&str]) -> Option<&'a str> {
    let alnum: Vec<(usize, char)> = line
        .char_indices()
        .filter(|(_, c)| c.is_ascii_alphanumeric())
        .collect();
    let compact_line: String = alnum.iter().map(|(_, c)| c.to_ascii_uppercase()).collect();

    let mut best: Option<(f32, usize)> = None;
    for pat in patterns {
        let label = fuzzy::compact(pat);
        if label.len() < FUZZY_LABEL_MIN_LEN {
            continue;
        }
        for n in [label.len() - 1, label.len(), label.len() + 1] {
            if n > compact_line.len() {
                continue;
            }
            let score = fuzzy::similarity(&compact_line[..n], &label);
            if score >= FUZZY_LABEL_MIN_SIMILARITY && best.is_none_or(|(s, _)| score > s) {
                best = Some((score, n));
            }
        }
    }
    let (_, consumed) = best?;
    let (idx, ch) = alnum[consumed - 1];
    Some(&line[idx + ch.len_utf8()..])
}

fn parse_gender(val: &str) -> Option<String> {
    let upper = val.to_uppercase();
    if upper.contains("LAKI") || upper.contains("LAK1") || upper.contains("LAK") {
        Some("LAKI-LAKI".to_string())
    } else if upper.contains("PEREMPUAN") || upper.contains("WANITA") {
        Some("PEREMPUAN".to_string())
    } else {
        // Jangan kembalikan teks noise sebagai gender; biarkan fallback NIK yang mengisi dengan tepat
        None
    }
}

fn parse_blood_type(raw: &str) -> String {
    let upper = raw.to_uppercase();
    if let Some(rest) = upper.strip_prefix('0') {
        format!("O{}", rest)
    } else {
        upper
    }
}

fn parse_religion(val: &str) -> Option<String> {
    let upper = val.to_uppercase();
    for religion in [
        "ISLAM",
        "KRISTEN",
        "KATOLIK",
        "HINDU",
        "BUDDHA",
        "KHONGHUCU",
    ] {
        if upper.contains(religion) {
            return Some(religion.to_string());
        }
    }
    if upper.contains("KATHOLIK") || upper.contains("ATHOLIK") {
        return Some("KATOLIK".to_string());
    }
    if upper.contains("BUDHA") {
        return Some("BUDDHA".to_string());
    }
    if fuzzy::compact(&upper).contains("KONGHUCU") {
        return Some("KHONGHUCU".to_string());
    }
    if upper.contains("KEPERCAYAAN") {
        return Some("KEPERCAYAAN TERHADAP TUHAN YME".to_string());
    }
    let cleaned = clean_value(val)?;
    fuzzy::snap(&cleaned, RELIGIONS, 0.7, 0.1)
        .map(str::to_string)
        .or(Some(cleaned))
}

fn parse_occupation(val: &str) -> Option<String> {
    let cleaned = clean_value(val)?;
    fuzzy::snap(&cleaned, OCCUPATIONS, 0.8, 0.05)
        .map(str::to_string)
        .or(Some(cleaned))
}

fn parse_nationality(val: &str) -> Option<String> {
    let upper = val.to_uppercase();
    if upper.contains("WNA") {
        Some("WNA".to_string())
    } else if upper.contains("WNI")
        || upper.contains("WN1")
        || upper.contains("WN!")
        || upper.contains("WNT")
        || upper.contains("WNL")
        || upper.trim_start().starts_with("WN ")
        || upper.trim() == "WN"
    {
        Some("WNI".to_string())
    } else {
        clean_value(val)
    }
}

fn parse_marital_status(val: &str) -> Option<String> {
    let c = fuzzy::compact(val);
    if c.contains("BELUMKAWIN") {
        return Some("BELUM KAWIN".to_string());
    }
    if c.contains("CERAIMATI") {
        return Some("CERAI MATI".to_string());
    }
    let base = if c.contains("CERAIHIDUP") {
        "CERAI HIDUP"
    } else if c.contains("KAWIN") {
        "KAWIN"
    } else {
        let cleaned = clean_value(val)?;
        return fuzzy::snap(&cleaned, MARITAL_STATUSES, 0.75, 0.1)
            .map(str::to_string)
            .or(Some(cleaned));
    };
    // Permendagri 6/2026 membedakan perkawinan/perceraian yang tercatat dan belum tercatat.
    let suffix = if c.contains("BELUMTERCATAT") {
        " BELUM TERCATAT"
    } else if c.contains("TERCATAT") {
        " TERCATAT"
    } else {
        ""
    };
    Some(format!("{base}{suffix}"))
}

fn extract_date(val: &str) -> Option<String> {
    let caps = re_date().captures(val)?;
    let d = fix_ocr_digits(&caps[1]);
    let m = fix_ocr_digits(&caps[2]);
    let y = fix_ocr_digits(&caps[3]);
    if d.len() == 2 && m.len() == 2 && y.len() == 4 {
        Some(format!("{}-{}-{}", d, m, y))
    } else {
        None
    }
}

fn parse_expiry_date(val: &str) -> Option<String> {
    let upper = val.to_uppercase();
    if upper.contains("SEUMUR") || upper.contains("HIDUP") {
        return Some("SEUMUR HIDUP".to_string());
    }
    if let Some(date) = extract_date(val) {
        return Some(date);
    }
    clean_value(val)
}

fn derive_from_nik(id_number: &str) -> Option<(String, String)> {
    let info = nik::decode(Some(id_number));
    Some((info.birth_date?, info.gender?))
}

fn extract_colon_or_rest(line: &str) -> Option<String> {
    if let Some(pos) = line.find(':') {
        return clean_value(&line[pos + 1..]);
    }
    let mut parts = line.splitn(2, ' ');
    let _first = parts.next();
    parts.next().and_then(clean_value)
}

#[derive(Default)]
struct LineIndices {
    nik: Option<usize>,
    ttl: Option<usize>,
    alamat: Option<usize>,
    rtrw: Option<usize>,
    kel: Option<usize>,
    agama: Option<usize>,
    status: Option<usize>,
    kwg: Option<usize>,
}

fn parse_province_line(upper: &str) -> Option<String> {
    for (kw, offset) in [("PROVINSI", 8), ("VINSI ", 6)] {
        if let Some(pos) = upper.find(kw) {
            let rest = upper[pos + offset..].replace('\'', "");
            if let Some(val) = clean_value(&rest) {
                let choices = nik::province_choices();
                let val = fuzzy::snap(&val, &choices, 0.75, 0.05)
                    .map(str::to_string)
                    .unwrap_or(val);
                return Some(format!("PROVINSI {}", val));
            }
        }
    }
    None
}

/// Header kabupaten/kota selalu di awal baris: kata kunci di tengah baris (alamat "JL KOTA BARU",
/// tempat lahir "JAKARTA") bukan header.
const CITY_KEYWORD_MAX_POS: usize = 3;

fn parse_city_line(upper: &str) -> Option<String> {
    for kw in ["KABUPATEN", "KABUPATEEN", "KOTA", "JAKARTA"] {
        if let Some(pos) = upper.find(kw).filter(|p| *p <= CITY_KEYWORD_MAX_POS) {
            let rest = upper[pos + kw.len()..].trim();
            let norm_kw = if kw == "KABUPATEEN" { "KABUPATEN" } else { kw };
            if let Some(val) = clean_value(rest) {
                return Some(format!("{} {}", norm_kw, val));
            }
        }
    }
    None
}

fn parse_ttl_value(after: &str, data: &mut KtpData) {
    if let Some(caps) = re_date().captures(after) {
        data.birthday = extract_date(after);
        let before_date = &after[..caps.get(0).map_or(0, |m| m.start())];
        let place = before_date.trim_end_matches([',', '.', '-', ' ']);
        data.place_of_birth = clean_value(place);
        return;
    }

    let split_idx = after
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(after.len());
    let place_part = after[..split_idx].trim_end_matches([',', '.', '-', ' ']);
    data.place_of_birth = clean_value(place_part);
}

fn parse_gender_and_blood_value(after: &str, data: &mut KtpData) {
    if let Some(caps) = re_gol_darah().captures(after) {
        data.blood_type = Some(parse_blood_type(&caps[1]));
        let before_gd = &after[..caps.get(0).map_or(after.len(), |m| m.start())];
        data.gender = parse_gender(before_gd);
    } else {
        data.gender = parse_gender(after);
    }
}

fn parse_rtrw_value(text: &str, allow_raw_fallback: bool) -> Option<String> {
    if let Some(caps) = re_rtrw().captures(text) {
        let rt = fix_ocr_digits(&caps[1]);
        let rw = fix_ocr_digits(&caps[2]);
        return Some(format!("{:0>3}/{:0>3}", rt, rw));
    }
    let digits = fix_ocr_digits(text);
    if digits.len() == 6 {
        return Some(format!("{}/{}", &digits[0..3], &digits[3..6]));
    }
    if digits.len() == 7 && matches!(digits.as_bytes()[3], b'7' | b'1') {
        return Some(format!("{}/{}", &digits[0..3], &digits[4..7]));
    }
    if allow_raw_fallback {
        clean_value(text)
    } else {
        None
    }
}

fn try_parse_region_header(upper: &str, data: &mut KtpData) -> bool {
    // Header provinsi & kabupaten/kota selalu tercetak di atas baris NIK.
    if data.id_number.is_some() {
        return false;
    }
    if data.province.is_none() {
        if let Some(province) = parse_province_line(upper) {
            data.province = Some(province);
            return true;
        }
    }
    if data.city.is_none() {
        if let Some(city) = parse_city_line(upper) {
            data.city = Some(city);
            return true;
        }
    }
    false
}

fn try_parse_identity_fields(
    idx: usize,
    line: &str,
    data: &mut KtpData,
    indices: &mut LineIndices,
) -> bool {
    if data.id_number.is_none() {
        if let Some(nik) =
            extract_after_label(line, &["NIK", "N1K", "NLK"]).and_then(extract_nik_from_str)
        {
            data.id_number = Some(nik);
            indices.nik = Some(idx);
            return true;
        }
    }
    if data.name.is_none() {
        if let Some(after) = extract_after_label(line, &["NAMA", "NARNA"]) {
            data.name = clean_value(after);
            return true;
        }
    }
    if data.place_of_birth.is_none() && data.birthday.is_none() {
        if let Some(after) = extract_after_label(line, TTL_LABELS) {
            indices.ttl = Some(idx);
            parse_ttl_value(after, data);
            return true;
        }
    }
    if data.gender.is_none() {
        if let Some(after) = extract_after_label(line, GENDER_LABELS) {
            parse_gender_and_blood_value(after, data);
            return true;
        }
    }
    false
}

fn try_parse_address_fields(
    idx: usize,
    line: &str,
    data: &mut KtpData,
    indices: &mut LineIndices,
) -> bool {
    if data.address.is_none() {
        if let Some(after) = extract_after_label(line, &["ALAMAT", "ALARNAT", "ALAMAK"]) {
            data.address = clean_value(after);
            indices.alamat = Some(idx);
            return true;
        }
    }
    if data.rtrw.is_none() {
        if let Some(after) = extract_after_label(line, &["RT/RW", "RT / RW", "RTRW"]) {
            indices.rtrw = Some(idx);
            data.rtrw = parse_rtrw_value(after, true);
            return true;
        }
    }
    if data.village.is_none() {
        if let Some(after) = extract_after_label(line, VILLAGE_LABELS) {
            data.village = clean_value(after);
            indices.kel = Some(idx);
            return true;
        }
    }
    if data.district.is_none() {
        if let Some(after) = extract_after_label(line, &["KECAMATAN", "KECARNATAN"]) {
            data.district = clean_value(after);
            return true;
        }
    }
    false
}

fn try_parse_personal_fields(
    idx: usize,
    line: &str,
    data: &mut KtpData,
    indices: &mut LineIndices,
) -> bool {
    if data.religion.is_none() {
        if let Some(after) = extract_after_label(line, &["AGAMA", "AGARNA", "AOAMA"]) {
            data.religion = parse_religion(after);
            indices.agama = Some(idx);
            return true;
        }
    }
    if data.marital_status.is_none() {
        if let Some(after) = extract_after_label(line, MARITAL_LABELS) {
            data.marital_status = parse_marital_status(after);
            indices.status = Some(idx);
            return true;
        }
    }
    if data.occupation.is_none() {
        if let Some(after) =
            extract_after_label(line, &["PEKERJAAN", "POKERJAAN", "POKERAAN", "KERJAAN"])
        {
            data.occupation = parse_occupation(after);
            return true;
        }
    }
    if data.nationality.is_none() {
        if let Some(after) =
            extract_after_label(line, &["KEWARGANEGARAAN", "KEWAGANEGARAAN", "KEWARGA"])
        {
            data.nationality = parse_nationality(after);
            indices.kwg = Some(idx);
            return true;
        }
    }
    if data.expiry_date.is_none() {
        if let Some(after) = extract_after_label(line, EXPIRY_LABELS) {
            data.expiry_date = parse_expiry_date(after);
            return true;
        }
    }
    false
}

fn parse_labeled_lines(lines: &[String], data: &mut KtpData) -> LineIndices {
    let mut indices = LineIndices::default();
    for (idx, line) in lines.iter().enumerate() {
        let upper = line.to_uppercase();
        if try_parse_region_header(&upper, data)
            || try_parse_identity_fields(idx, line, data, &mut indices)
        {
            continue;
        }
        if data.blood_type.is_none() {
            if let Some(caps) = re_gol_darah().captures(line) {
                data.blood_type = Some(parse_blood_type(&caps[1]));
            }
        }
        if try_parse_address_fields(idx, line, data, &mut indices) {
            continue;
        }
        try_parse_personal_fields(idx, line, data, &mut indices);
    }
    indices
}

fn merge_multiline_address(lines: &[String], data: &mut KtpData, indices: &LineIndices) {
    let (Some(ai), Some(ri)) = (indices.alamat, indices.rtrw) else {
        return;
    };
    if ri <= ai + 1 {
        return;
    }
    let Some(ref mut addr) = data.address else {
        return;
    };
    for cont in &lines[ai + 1..ri] {
        if let Some(extra) = clean_value(cont) {
            addr.push(' ');
            addr.push_str(&extra);
        }
    }
}

fn line_immediately_after(
    lines: &[String],
    prev_idx: Option<usize>,
    next_limit: Option<usize>,
) -> Option<&str> {
    let candidate_idx = prev_idx? + 1;
    let within_limit = next_limit.is_none_or(|limit| candidate_idx < limit);
    if within_limit {
        lines.get(candidate_idx).map(String::as_str)
    } else {
        None
    }
}

fn apply_rtrw_positional_fallback(lines: &[String], data: &mut KtpData, indices: &LineIndices) {
    if data.rtrw.is_some() {
        return;
    }
    if let (Some(ai), Some(ki)) = (indices.alamat, indices.kel) {
        if ki > ai + 1 {
            data.rtrw = parse_rtrw_value(&lines[ki - 1], false);
        }
    }
}

fn apply_agama_to_kwg_fallbacks(lines: &[String], data: &mut KtpData, indices: &mut LineIndices) {
    // Di antara Agama dan Kewarganegaraan selalu ada Status Perkawinan lalu Pekerjaan
    let (Some(ai), Some(ki)) = (indices.agama, indices.kwg) else {
        return;
    };
    if data.marital_status.is_none() && ai + 1 < ki {
        if let Some(val) = lines.get(ai + 1).and_then(|l| extract_colon_or_rest(l)) {
            data.marital_status = parse_marital_status(&val);
            indices.status = Some(ai + 1);
        }
    }
    if data.occupation.is_none() && ai + 2 < ki {
        data.occupation = lines
            .get(ai + 2)
            .and_then(|l| extract_colon_or_rest(l))
            .and_then(|v| parse_occupation(&v));
    }
}

fn apply_positional_fallbacks(lines: &[String], data: &mut KtpData, indices: &mut LineIndices) {
    if data.name.is_none() {
        data.name =
            line_immediately_after(lines, indices.nik, indices.ttl).and_then(extract_colon_or_rest);
    }
    apply_rtrw_positional_fallback(lines, data, indices);
    if data.district.is_none() {
        data.district = line_immediately_after(lines, indices.kel, indices.agama)
            .and_then(extract_colon_or_rest);
    }
    apply_agama_to_kwg_fallbacks(lines, data, indices);
    if data.occupation.is_none() {
        data.occupation = line_immediately_after(lines, indices.status, indices.kwg)
            .and_then(extract_colon_or_rest)
            .and_then(|v| parse_occupation(&v));
    }
    if data.expiry_date.is_none() {
        data.expiry_date =
            line_immediately_after(lines, indices.kwg, None).and_then(parse_expiry_date);
    }
}

fn apply_nik_fallbacks(lines: &[String], data: &mut KtpData, derived: &mut Vec<&'static str>) {
    if data.id_number.is_none() {
        data.id_number = lines
            .iter()
            .filter_map(|line| extract_nik_from_str(line))
            .find(|nik| is_valid_indonesian_nik(nik));
    }

    if let Some((derived_dob, derived_gender)) = data.id_number.as_deref().and_then(derive_from_nik)
    {
        if data.birthday.is_none() {
            data.birthday = Some(derived_dob);
            derived.push("birthday");
        }
        if data.gender.is_none() {
            data.gender = Some(derived_gender);
            derived.push("gender");
        }
    }
}

fn has_religion_keyword(upper: &str) -> bool {
    [
        "ISLAM",
        "KRISTEN",
        "KATOLIK",
        "KATHOLIK",
        "HINDU",
        "BUDDHA",
        "BUDHA",
        "KHONGHUCU",
    ]
    .iter()
    .any(|kw| upper.contains(kw))
}

fn has_marital_keyword(upper: &str) -> bool {
    let c = fuzzy::compact(upper);
    [
        "BELUMKAWIN",
        "CERAIHIDUP",
        "CERAIMATI",
        "KAWINTERCATAT",
        "KAWINBELUMTERCATAT",
    ]
    .iter()
    .any(|kw| c.contains(kw))
}

fn apply_content_fallbacks(lines: &[String], data: &mut KtpData) {
    for line in lines {
        let upper = line.to_uppercase();
        if data.religion.is_none() && has_religion_keyword(&upper) {
            data.religion = parse_religion(&upper);
        }
        if data.marital_status.is_none() && has_marital_keyword(&upper) {
            data.marital_status = parse_marital_status(&upper);
        }
        if data.nationality.is_none() && (upper.contains("WNI") || upper.contains("WNA")) {
            data.nationality = parse_nationality(&upper);
        }
    }
}

fn format_birth_place_birthday(place: Option<&str>, birthday: Option<&str>) -> Option<String> {
    match (place, birthday) {
        (Some(p), Some(b)) => Some(format!("{}, {}", p, b)),
        (Some(p), None) => Some(p.to_string()),
        (None, Some(b)) => Some(b.to_string()),
        (None, None) => None,
    }
}

fn parse_issue_block(issue_text: &str, data: &mut KtpData) {
    let mut place_parts: Vec<String> = Vec::new();
    for raw_line in issue_text.lines() {
        let line = re_multispace()
            .replace_all(raw_line.trim(), " ")
            .to_string();
        let upper = line.to_uppercase();
        if line.is_empty() || upper.contains("CAMSCANNER") || upper.contains("DIPINDAI") {
            continue;
        }
        if data.issue_date.is_none() {
            if let Some(d) = extract_date(&line) {
                data.issue_date = Some(d);
                continue;
            }
            // Baris nama kota/kabupaten penerbit (minimal 3 huruf alfabet)
            if line.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 3 {
                place_parts.push(upper);
            }
        }
    }
    if !place_parts.is_empty() {
        data.place_of_issue = Some(place_parts.join(" "));
    }
}

/// Mengurai teks mentah hasil OCR (bagian utama + blok penerbitan kanan bawah) menjadi `KtpData`.
#[cfg(test)]
pub fn parse_ktp(main_text: &str, issue_text: &str) -> KtpData {
    parse_ktp_detailed(main_text, issue_text).data
}

/// Seperti `parse_ktp`, ditambah daftar field yang diisi dari NIK.
pub fn parse_ktp_detailed(main_text: &str, issue_text: &str) -> ParsedKtp {
    let mut data = KtpData::default();
    let mut derived_from_nik = Vec::new();
    let lines: Vec<String> = main_text
        .lines()
        .map(|l| re_multispace().replace_all(l.trim(), " ").to_string())
        .filter(|l| !l.is_empty())
        .collect();

    let mut indices = parse_labeled_lines(&lines, &mut data);
    merge_multiline_address(&lines, &mut data, &indices);
    apply_positional_fallbacks(&lines, &mut data, &mut indices);
    apply_nik_fallbacks(&lines, &mut data, &mut derived_from_nik);
    apply_content_fallbacks(&lines, &mut data);
    data.birth_place_birthday =
        format_birth_place_birthday(data.place_of_birth.as_deref(), data.birthday.as_deref());
    parse_issue_block(issue_text, &mut data);

    ParsedKtp {
        data,
        derived_from_nik,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_full_ktp_with_issue_info() {
        let main = r#"
PROVINSI DKI JAKARTA
KOTA JAKARTA PUSAT
NIK : 3171010101900001
Nama : JOHN DOE
Tempat/Tgl Lahir : JAKARTA, 01-01-1990
Jenis Kelamin : LAKI-LAKI Gol. Darah : O
Alamat : JL MERDEKA NO
10
RT/RW : 001/002
Kel/Desa : GAMBIR
Kecamatan : GAMBIR
Agama : ISLAM
Status Perkawinan : BELUM KAWIN
Pekerjaan : KARYAWAN SWASTA
Kewarganegaraan : WNI
Berlaku Hingga : SEUMUR HIDUP
"#;
        let issue = "JAKARTA PUSAT\n15-09-2022";
        let ktp = parse_ktp(main, issue);

        assert_eq!(ktp.id_number.as_deref(), Some("3171010101900001"));
        assert_eq!(ktp.name.as_deref(), Some("JOHN DOE"));
        assert_eq!(ktp.blood_type.as_deref(), Some("O"));
        assert_eq!(ktp.religion.as_deref(), Some("ISLAM"));
        assert_eq!(ktp.gender.as_deref(), Some("LAKI-LAKI"));
        assert_eq!(
            ktp.birth_place_birthday.as_deref(),
            Some("JAKARTA, 01-01-1990")
        );
        assert_eq!(ktp.province.as_deref(), Some("PROVINSI DKI JAKARTA"));
        assert_eq!(ktp.city.as_deref(), Some("KOTA JAKARTA PUSAT"));
        assert_eq!(ktp.district.as_deref(), Some("GAMBIR"));
        assert_eq!(ktp.village.as_deref(), Some("GAMBIR"));
        assert_eq!(ktp.rtrw.as_deref(), Some("001/002"));
        assert_eq!(ktp.address.as_deref(), Some("JL MERDEKA NO 10"));
        assert_eq!(ktp.occupation.as_deref(), Some("KARYAWAN SWASTA"));
        assert_eq!(ktp.expiry_date.as_deref(), Some("SEUMUR HIDUP"));
        assert_eq!(ktp.nationality.as_deref(), Some("WNI"));
        assert_eq!(ktp.marital_status.as_deref(), Some("BELUM KAWIN"));
        assert_eq!(ktp.place_of_birth.as_deref(), Some("JAKARTA"));
        assert_eq!(ktp.birthday.as_deref(), Some("01-01-1990"));
        assert_eq!(ktp.issue_date.as_deref(), Some("15-09-2022"));
        assert_eq!(ktp.place_of_issue.as_deref(), Some("JAKARTA PUSAT"));
    }

    #[test]
    fn test_ocr_typos_are_corrected() {
        let main = r#"
PROVINSI JAWA BARAT
KABUPATEN BEKASI
NIK : 32160S55069S0003
Nama : SITI AMINAH
Tempat/Tgl Lahir : BEKASI, 15-06-1995
Jenis Kelamin : PEREMPUAN Gol. Darah : 0
Alamat : KP CIBARUSAH
RT/RW : 0O1/0O4
Kel/Desa : SUKAJAYA
Kecamatan : CIBARUSAH
Agama : lSLAM
Status Perkawinan : KAWlN
Pekerjaan : KARYAWAN SWASTE
Kewarganegaraan : WN1
Berlaku Hingga : SEUMUR HIDUP
"#;
        let ktp = parse_ktp(main, "BEKASI\n20-0l-2020");
        assert_eq!(ktp.id_number.as_deref(), Some("3216055506950003"));
        assert_eq!(ktp.blood_type.as_deref(), Some("O"));
        assert_eq!(ktp.rtrw.as_deref(), Some("001/004"));
        assert_eq!(ktp.religion.as_deref(), Some("ISLAM"));
        assert_eq!(ktp.marital_status.as_deref(), Some("KAWIN"));
        assert_eq!(ktp.occupation.as_deref(), Some("KARYAWAN SWASTA"));
        assert_eq!(ktp.nationality.as_deref(), Some("WNI"));
        assert_eq!(ktp.issue_date.as_deref(), Some("20-01-2020"));
        assert_eq!(ktp.place_of_issue.as_deref(), Some("BEKASI"));
    }

    #[test]
    fn test_province_is_snapped_to_official_name() {
        let ktp = parse_ktp("PROVINSI JAWA BRAT\nKOTA BANDUNG", "");
        assert_eq!(ktp.province.as_deref(), Some("PROVINSI JAWA BARAT"));
        assert_eq!(ktp.city.as_deref(), Some("KOTA BANDUNG"));
    }

    #[test]
    fn test_unknown_occupation_is_kept_as_read() {
        let ktp = parse_ktp("Pekerjaan : PENJAHIT KEBAYA", "");
        assert_eq!(ktp.occupation.as_deref(), Some("PENJAHIT KEBAYA"));
    }

    #[test]
    fn test_missing_birthday_and_gender_are_derived_from_nik() {
        let main = "NIK : 3171015506900001\nNama : JANE DOE";
        let parsed = parse_ktp_detailed(main, "");
        assert_eq!(parsed.data.birthday.as_deref(), Some("15-06-1990"));
        assert_eq!(parsed.data.gender.as_deref(), Some("PEREMPUAN"));
        assert_eq!(parsed.derived_from_nik, ["birthday", "gender"]);
    }

    #[test]
    fn test_nik_found_without_label() {
        let ktp = parse_ktp(
            "PROVINSI DKI JAKARTA\n3171010101900001\nNama : JOHN DOE",
            "",
        );
        assert_eq!(ktp.id_number.as_deref(), Some("3171010101900001"));
    }

    #[test]
    fn test_marital_status_permendagri_2026() {
        let cases = [
            ("Status Perkawinan : KAWIN TERCATAT", "KAWIN TERCATAT"),
            (
                "Status Perkawinan : KAWIN BELUM TERCATAT",
                "KAWIN BELUM TERCATAT",
            ),
            (
                "Status Perkawinan : CERAIHIDUPTERCATAT",
                "CERAI HIDUP TERCATAT",
            ),
            (
                "Status Perkawinan : CERAI HIDUP BELUM TERCATAT",
                "CERAI HIDUP BELUM TERCATAT",
            ),
            ("Status Perkawinan : CERAI MATI", "CERAI MATI"),
            ("Status Perkawinan : BELUM KAWIN", "BELUM KAWIN"),
            // KTP-el lama
            ("Status Perkawinan : KAWIN", "KAWIN"),
            ("Status Perkawinan : CERAI HIDUP", "CERAI HIDUP"),
        ];
        for (line, expected) in cases {
            let ktp = parse_ktp(line, "");
            assert_eq!(ktp.marital_status.as_deref(), Some(expected), "{line}");
        }
    }

    #[test]
    fn test_occupations_permendagri_2026_and_legacy() {
        let cases = [
            (
                "Pekerjaan : APARATUR SIPIL NEGARA (ASN)",
                "APARATUR SIPIL NEGARA (ASN)",
            ),
            ("Pekerjaan : PEGAWAI NEGERI SIPIL", "PEGAWAI NEGERI SIPIL"),
            (
                "Pekerjaan : PEGAWAINEGERI SIPIL (PNS)",
                "PEGAWAI NEGERI SIPIL (PNS)",
            ),
            ("Pekerjaan : KEPOLISIAN RI", "KEPOLISIAN RI"),
            ("Pekerjaan : TUKANG GlGI", "TUKANG GIGI"),
            ("Pekerjaan : BHIKKHU", "BHIKKHU"),
            (
                "Pekerjaan : PEKERJA PENGOLAHAN, KERAJINAN",
                "PEKERJA PENGOLAHAN, KERAJINAN",
            ),
            ("Pekerjaan : BIARAWAN", "BIARAWAN"),
        ];
        for (line, expected) in cases {
            let ktp = parse_ktp(line, "");
            assert_eq!(ktp.occupation.as_deref(), Some(expected), "{line}");
        }
        assert_eq!(OCCUPATIONS.len(), 108 + 6);
    }

    #[test]
    fn test_misread_labels_are_matched_fuzzily() {
        // "Lahir" terbaca "Labir", tanpa titik dua; "Kewarganegaraan" terbaca "Kewarganegaraam".
        let main = "NIK 3171010101900001\nNama JOHN DOE\nTempat/Tgl Labir : JAKARTA, 01-01-1990\nKewarganegaraam WNI";
        let parsed = parse_ktp_detailed(main, "");
        assert_eq!(parsed.data.place_of_birth.as_deref(), Some("JAKARTA"));
        assert_eq!(parsed.data.birthday.as_deref(), Some("01-01-1990"));
        assert_eq!(parsed.data.nationality.as_deref(), Some("WNI"));
        assert!(!parsed.derived_from_nik.contains(&"birthday"));
    }

    #[test]
    fn test_city_keyword_inside_other_lines_is_not_a_header() {
        let main = "PROVINSI JAWA BARAT\nNIK : 3171010101900001\nAlamat : JL KOTA BARU 5\nTempat/Tgl Lahir : JAKARTA, 01-01-1990";
        let ktp = parse_ktp(main, "");
        assert_eq!(ktp.city, None);
        assert_eq!(ktp.address.as_deref(), Some("JL KOTA BARU 5"));
        assert_eq!(ktp.place_of_birth.as_deref(), Some("JAKARTA"));
    }

    #[test]
    fn test_fuzzy_label_ignores_unrelated_lines() {
        assert_eq!(fuzzy_after_label("JLN MERDEKA NO 10", TTL_LABELS), None);
        assert_eq!(fuzzy_after_label("Nama : TEMPATAN", TTL_LABELS), None);
        assert_eq!(
            fuzzy_after_label("Tempat/Tgl Lahr PALEMBANG", TTL_LABELS).map(str::trim),
            Some("PALEMBANG")
        );
    }

    #[test]
    fn test_empty_text_gives_empty_data() {
        assert!(parse_ktp("", "").is_empty());
    }
}
