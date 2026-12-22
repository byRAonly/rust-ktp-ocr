//! Pencocokan teks hasil OCR ke daftar nilai baku e-KTP (agama, status, pekerjaan, ...).

/// Huruf & angka saja, kapital (`"Kong Hu-Cu"` -> `"KONGHUCU"`).
pub fn compact(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn levenshtein(a: &[u8], b: &[u8]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Kemiripan 0.0–1.0 (1 - jarak Levenshtein ternormalisasi).
pub fn similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 1.0;
    }
    1.0 - levenshtein(a, b) as f32 / longest as f32
}

/// Samakan `value` ke salah satu `choices` bila cukup mirip (dibandingkan tanpa spasi/tanda baca).
///
/// - `cutoff`: kemiripan minimum kandidat terbaik.
/// - `margin`: kandidat terbaik harus unggul sejauh ini dari kandidat kedua (hindari tebakan ambigu).
///
/// Mengembalikan `None` bila tidak ada kandidat yang memenuhi syarat.
pub fn snap<'a>(value: &str, choices: &[&'a str], cutoff: f32, margin: f32) -> Option<&'a str> {
    let c = compact(value);
    if c.is_empty() {
        return None;
    }
    let mut scored: Vec<(f32, &'a str)> = choices
        .iter()
        .map(|choice| (similarity(&c, &compact(choice)), *choice))
        .collect();
    scored.sort_by(|x, y| y.0.total_cmp(&x.0));
    let (best_score, best) = *scored.first()?;
    if best_score >= 1.0 {
        return Some(best);
    }
    let runner_up = scored.get(1).map_or(0.0, |s| s.0);
    (best_score >= cutoff && best_score - runner_up >= margin).then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_bounds() {
        assert_eq!(similarity("ISLAM", "ISLAM"), 1.0);
        assert!(similarity("ISIAM", "ISLAM") >= 0.8);
        assert!(similarity("ABC", "XYZ") < 0.1);
        assert_eq!(similarity("", ""), 1.0);
    }

    #[test]
    fn snap_exact_and_fuzzy() {
        let choices = ["BELUM KAWIN", "KAWIN", "CERAI HIDUP", "CERAI MATI"];
        assert_eq!(snap("BELUMKAWIN", &choices, 0.8, 0.0), Some("BELUM KAWIN"));
        assert_eq!(snap("CERAl HIDUP", &choices, 0.8, 0.0), Some("CERAI HIDUP"));
        assert_eq!(snap("KAWlN", &choices, 0.75, 0.0), Some("KAWIN"));
        assert_eq!(snap("XXXXXX", &choices, 0.8, 0.0), None);
        assert_eq!(snap("", &choices, 0.8, 0.0), None);
    }

    #[test]
    fn snap_respects_margin() {
        let choices = ["KARYAWAN BUMN", "KARYAWAN BUMD"];
        assert_eq!(snap("KARYAWAN BUM", &choices, 0.8, 0.1), None);
        assert_eq!(
            snap("KARYAWAN BUMN", &choices, 0.8, 0.1),
            Some("KARYAWAN BUMN")
        );
    }
}
