use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage};
use oar_ocr::prelude::{OAROCRBuilder, OAROCR};
use tokio::sync::OwnedSemaphorePermit;

use crate::models::ocr::{KtpData, OcrMeta};
use crate::services::{fuzzy, ktp_parser, nik, verify};

pub const MIN_DIMENSION: u32 = 100;
pub const MAX_DIMENSION: u32 = 4096;

/// Kemiringan baris di atas ini (~11°) dianggap salah ukur dan tidak dikoreksi.
const MAX_DESKEW_SLOPE: f32 = 0.2;
/// Baris dianggap sumber nilai field bila kemiripannya minimal segini.
const MIN_LOCATE_SIMILARITY: f32 = 0.6;

#[derive(Debug)]
pub enum OcrError {
    /// Request multipart rusak / field `image` tidak ada (400).
    BadRequest(String),
    /// Berkas bukan JPEG/PNG (415).
    InvalidFormat(String),
    /// Berkas kosong atau dimensi di luar rentang (400).
    InvalidSize(String),
    /// Berkas melebihi batas ukuran (413).
    TooLarge(String),
    /// Gambar valid tetapi tidak ada field KTP terbaca (422).
    NoResult,
    /// OCR melewati batas waktu (504).
    Timeout,
    Internal(String),
}

/// Hasil OCR yang siap dikirim: data KTP + metadata.
#[derive(Debug)]
pub struct OcrOutput {
    pub data: KtpData,
    pub meta: OcrMeta,
}

// ---------------------------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------------------------

static PPOCRV6_ENGINE: OnceLock<Result<Mutex<OAROCR>, String>> = OnceLock::new();

/// Memuat model dari `model_dir` (sekali saja). Dipanggil saat startup agar request pertama tidak lambat
/// dan `/api/v1/ready` bisa melaporkan kesiapan model.
pub fn init_engine(model_dir: &str) -> Result<(), String> {
    let cell = PPOCRV6_ENGINE.get_or_init(|| {
        let base = PathBuf::from(model_dir);
        let det = base.join("det.onnx");
        let rec = base.join("rec.onnx");
        let dict = base.join("dict.txt");

        let ocr = OAROCRBuilder::new(det, rec, dict)
            .build()
            .map_err(|e| format!("Gagal memuat model PP-OCRv6 dari {:?}: {}", base, e))?;

        log::info!("✅ Model PP-OCRv6 berhasil dimuat dari {:?}", base);
        Ok(Mutex::new(ocr))
    });
    cell.as_ref().map(|_| ()).map_err(Clone::clone)
}

/// `true` bila model sudah dimuat dan siap dipakai.
pub fn engine_ready() -> bool {
    matches!(PPOCRV6_ENGINE.get(), Some(Ok(_)))
}

fn get_engine() -> Result<&'static Mutex<OAROCR>, OcrError> {
    match PPOCRV6_ENGINE.get() {
        Some(Ok(engine)) => Ok(engine),
        Some(Err(e)) => Err(OcrError::Internal(e.clone())),
        None => Err(OcrError::Internal("Model OCR belum dimuat".to_string())),
    }
}

// ---------------------------------------------------------------------------------------------
// Penyusunan baris
// ---------------------------------------------------------------------------------------------

/// Satu baris teks hasil OCR beserta skor keyakinan terendah dari box-box penyusunnya.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    pub text: String,
    pub score: Option<f32>,
}

#[derive(Debug, Clone)]
struct PositionedBlock {
    text: String,
    score: Option<f32>,
    x_min: f32,
    x_max: f32,
    y_min: f32,
    y_max: f32,
    y_center: f32,
    height: f32,
    /// Kemiringan tepi atas box (dy/dx).
    slope: f32,
}

impl PositionedBlock {
    fn x_center(&self) -> f32 {
        (self.x_min + self.x_max) / 2.0
    }
}

fn median(mut values: Vec<f32>) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    let mid = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        (values[mid - 1] + values[mid]) / 2.0
    } else {
        values[mid]
    })
}

/// Koreksi kemiringan: pada foto miring, ujung kanan satu baris bisa sejajar dengan baris lain.
/// Posisi vertikal digeser dengan kemiringan median box lebar (box pendek kemiringannya tidak stabil).
fn deskew(blocks: &mut [PositionedBlock]) {
    let wide: Vec<f32> = blocks
        .iter()
        .filter(|b| b.x_max - b.x_min >= 3.0 * b.height)
        .map(|b| b.slope)
        .collect();
    let slope = median(wide).unwrap_or(0.0);
    if slope.abs() > MAX_DESKEW_SLOPE || slope == 0.0 {
        return;
    }
    for b in blocks.iter_mut() {
        let shift = slope * b.x_center();
        b.y_min -= shift;
        b.y_max -= shift;
        b.y_center -= shift;
    }
}

fn can_merge_into_row(row: &[PositionedBlock], block: &PositionedBlock) -> bool {
    let count = row.len() as f32;
    let avg_y: f32 = row.iter().map(|b| b.y_center).sum::<f32>() / count;
    let avg_h: f32 = row.iter().map(|b| b.height).sum::<f32>() / count;
    let row_y_min = row.iter().map(|b| b.y_min).fold(f32::MAX, f32::min);
    let row_y_max = row.iter().map(|b| b.y_max).fold(f32::MIN, f32::max);
    let overlap = (row_y_max.min(block.y_max) - row_y_min.max(block.y_min)).max(0.0);
    let min_h = avg_h.min(block.height).max(1.0);

    (block.y_center - avg_y).abs() <= avg_h * 0.38 && (overlap / min_h) >= 0.45
}

fn format_blocks_as_rows(mut blocks: Vec<PositionedBlock>) -> Vec<OcrLine> {
    blocks.sort_by(|a, b| a.y_center.total_cmp(&b.y_center));
    let mut rows: Vec<Vec<PositionedBlock>> = Vec::new();

    for block in blocks {
        if let Some(last_row) = rows.last_mut().filter(|r| can_merge_into_row(r, &block)) {
            last_row.push(block);
        } else {
            rows.push(vec![block]);
        }
    }

    rows.into_iter()
        .map(|mut row| {
            row.sort_by(|a, b| a.x_min.total_cmp(&b.x_min));
            let score = row.iter().filter_map(|b| b.score).reduce(f32::min);
            let text = row
                .into_iter()
                .map(|b| b.text)
                .collect::<Vec<_>>()
                .join(" ");
            OcrLine { text, score }
        })
        .collect()
}

/// Memisahkan blok teks menjadi:
/// 1. baris utama e-KTP (header + kolom field kiri/tengah)
/// 2. blok di area kanan bawah di bawah pasfoto (placeOfIssue & issueDate)
fn group_blocks_into_sections(
    mut positioned: Vec<PositionedBlock>,
) -> (Vec<OcrLine>, Vec<OcrLine>) {
    if positioned.is_empty() {
        return (Vec::new(), Vec::new());
    }
    deskew(&mut positioned);

    // Estimasi area kartu KTP dari rentang koordinat teks yang terdeteksi
    let card_x_min = positioned.iter().map(|b| b.x_min).fold(f32::MAX, f32::min);
    let card_x_max = positioned.iter().map(|b| b.x_max).fold(f32::MIN, f32::max);
    let card_y_min = positioned.iter().map(|b| b.y_min).fold(f32::MAX, f32::min);
    let card_y_max = positioned.iter().map(|b| b.y_max).fold(f32::MIN, f32::max);
    let card_w = (card_x_max - card_x_min).max(1.0);
    let card_h = (card_y_max - card_y_min).max(1.0);

    let (issue_blocks, main_blocks): (Vec<_>, Vec<_>) = positioned.drain(..).partition(|b| {
        let rel_x = (b.x_min - card_x_min) / card_w;
        let rel_y = (b.y_center - card_y_min) / card_h;
        // Area di bawah pasfoto kanan: x >= 66% lebar kartu dan y >= 55% tinggi kartu
        rel_x >= 0.66 && rel_y >= 0.55
    });

    (
        format_blocks_as_rows(main_blocks),
        format_blocks_as_rows(issue_blocks),
    )
}

fn sanitize_region_text(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii() && !c.is_ascii_control())
        .collect::<String>()
        .trim()
        .to_string()
}

fn join_lines(lines: &[OcrLine]) -> String {
    lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn run_ppocrv6(rgb: RgbImage) -> Result<(Vec<OcrLine>, Vec<OcrLine>), OcrError> {
    let engine = get_engine()?;
    let guard = engine
        .lock()
        .map_err(|_| OcrError::Internal("OCR engine lock terganggu".to_string()))?;

    let results = guard
        .predict(&[rgb])
        .map_err(|e| OcrError::Internal(format!("Inferensi PP-OCRv6 gagal: {}", e)))?;
    drop(guard);

    let Some(page) = results.into_iter().next() else {
        return Ok((Vec::new(), Vec::new()));
    };

    let positioned: Vec<PositionedBlock> = page
        .text_regions
        .into_iter()
        .filter_map(|region| {
            let text = sanitize_region_text(region.text.as_deref()?);
            let points = &region.bounding_box.points;
            if text.is_empty() || points.is_empty() {
                return None;
            }
            let (x_min, x_max, y_min, y_max) = points.iter().fold(
                (f32::MAX, f32::MIN, f32::MAX, f32::MIN),
                |(xmin, xmax, ymin, ymax), pt| {
                    (
                        xmin.min(pt.x),
                        xmax.max(pt.x),
                        ymin.min(pt.y),
                        ymax.max(pt.y),
                    )
                },
            );
            // Titik box berurutan kiri-atas, kanan-atas, ...: kemiringan dari tepi atas.
            let slope = match points.as_slice() {
                [p0, p1, ..] if p1.x - p0.x > 0.0 => (p1.y - p0.y) / (p1.x - p0.x),
                _ => 0.0,
            };
            Some(PositionedBlock {
                text,
                score: region.confidence,
                x_min,
                x_max,
                y_min,
                y_max,
                y_center: (y_min + y_max) / 2.0,
                height: (y_max - y_min).max(1.0),
                slope,
            })
        })
        .collect();

    Ok(group_blocks_into_sections(positioned))
}

// ---------------------------------------------------------------------------------------------
// Validasi & pra-proses gambar
// ---------------------------------------------------------------------------------------------

/// Decode gambar JPEG/PNG dengan validasi format & dimensi *sebelum* piksel di-decode
/// (mencegah "decompression bomb"), lalu terapkan orientasi EXIF (foto ponsel yang tersimpan miring).
pub fn decode_image(image_bytes: &[u8]) -> Result<DynamicImage, OcrError> {
    let fmt = image::guess_format(image_bytes)
        .map_err(|e| OcrError::InvalidFormat(format!("Unable to detect image format: {}", e)))?;
    if !matches!(fmt, ImageFormat::Jpeg | ImageFormat::Png) {
        return Err(OcrError::InvalidFormat(format!(
            "Detected image format {:?}, expected JPEG or PNG",
            fmt
        )));
    }

    let mut decoder = ImageReader::with_format(Cursor::new(image_bytes), fmt)
        .into_decoder()
        .map_err(|e| OcrError::InvalidFormat(format!("Failed to read image header: {}", e)))?;

    let (w, h) = decoder.dimensions();
    if w < MIN_DIMENSION || h < MIN_DIMENSION || w > MAX_DIMENSION || h > MAX_DIMENSION {
        return Err(OcrError::InvalidSize(format!(
            "Image dimensions {}x{} out of allowed range {}x{}..{}x{}",
            w, h, MIN_DIMENSION, MIN_DIMENSION, MAX_DIMENSION, MAX_DIMENSION
        )));
    }

    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)
        .map_err(|e| OcrError::InvalidFormat(format!("Failed to decode image: {}", e)))?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// Upscale foto kecil + horizontal stretch 1.2x agar celah spasi antar kata lebih terbaca oleh PP-OCRv6.
fn preprocess(img: DynamicImage) -> RgbImage {
    let (w, h) = (img.width(), img.height());
    let (base_w, base_h) = if w < 1400 {
        let nh = ((h as f64) * (1400.0 / w as f64)).round() as u32;
        (1400, nh.max(1))
    } else {
        (w, h)
    };
    let stretched_w = ((base_w as f64) * 1.20).round() as u32;
    img.resize_exact(stretched_w, base_h, FilterType::Lanczos3)
        .unsharpen(0.8, 3)
        .adjust_contrast(8.0)
        .to_rgb8()
}

// ---------------------------------------------------------------------------------------------
// Skor keyakinan per field
// ---------------------------------------------------------------------------------------------

/// Kemiripan terbaik `needle` dengan potongan `haystack` sepanjang `needle` (keduanya sudah `compact`).
fn best_window_similarity(haystack: &str, needle: &str) -> f32 {
    if needle.is_empty() || haystack.is_empty() {
        return 0.0;
    }
    if haystack.contains(needle) {
        return 1.0;
    }
    if haystack.len() <= needle.len() {
        return fuzzy::similarity(haystack, needle);
    }
    (0..=haystack.len() - needle.len())
        .map(|i| fuzzy::similarity(&haystack[i..i + needle.len()], needle))
        .fold(0.0, f32::max)
}

/// Skor OCR baris tempat nilai tiap field ditemukan. Field gabungan/turunan dihitung dari komponennya.
fn field_confidence(data: &KtpData, lines: &[OcrLine], derived: &[&str]) -> BTreeMap<String, f32> {
    let compact_lines: Vec<(String, Option<f32>)> = lines
        .iter()
        .map(|l| (fuzzy::compact(&l.text), l.score))
        .collect();
    let mut out = BTreeMap::new();
    for (name, value) in data.fields() {
        let Some(value) = value else { continue };
        if derived.contains(&name) || name == "birthPlaceBirthday" {
            continue;
        }
        let needle = fuzzy::compact(value);
        let best = compact_lines
            .iter()
            .filter_map(|(text, score)| Some((best_window_similarity(text, &needle), (*score)?)))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((similarity, score)) = best.filter(|(s, _)| *s >= MIN_LOCATE_SIMILARITY) {
            // Nilai yang dikoreksi (snap) mendapat skor sebanding dengan kemiripannya.
            out.insert(name.to_string(), round3(score * similarity));
        }
    }
    let combined = [out.get("placeOfBirth"), out.get("birthday")]
        .into_iter()
        .flatten()
        .copied()
        .reduce(f32::min);
    if let (Some(score), Some(_)) = (combined, data.birth_place_birthday.as_ref()) {
        out.insert("birthPlaceBirthday".to_string(), score);
    }
    out
}

fn round3(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

// ---------------------------------------------------------------------------------------------
// Pipeline
// ---------------------------------------------------------------------------------------------

fn process(image_bytes: &[u8], started: Instant) -> Result<OcrOutput, OcrError> {
    let img = decode_image(image_bytes)?;
    let (image_width, image_height) = (img.width(), img.height());

    let (main_lines, issue_lines) = run_ppocrv6(preprocess(img))?;
    let parsed =
        ktp_parser::parse_ktp_detailed(&join_lines(&main_lines), &join_lines(&issue_lines));
    if parsed.data.is_empty() {
        return Err(OcrError::NoResult);
    }

    let all_lines: Vec<OcrLine> = main_lines.into_iter().chain(issue_lines).collect();
    let derived = parsed.derived_from_nik.as_slice();
    let nik_info = nik::decode(parsed.data.id_number.as_deref());
    let checks = verify::cross_check(&parsed.data, &nik_info, derived);
    let warnings = verify::warnings(&parsed.data, &checks, derived, image_width, image_height);

    let meta = OcrMeta {
        elapsed_ms: started.elapsed().as_millis() as u64,
        image_width,
        image_height,
        fields_found: parsed.data.fields_found(),
        confidence: field_confidence(&parsed.data, &all_lines, derived),
        derived_from_nik: derived.iter().map(|s| s.to_string()).collect(),
        nik_info,
        checks,
        warnings,
    };
    // Data pribadi: yang ditulis ke log hanya angka, tidak pernah nilai field.
    log::info!(
        "KTP OCR selesai: {}/{} field, {} ms",
        meta.fields_found,
        KtpData::FIELD_COUNT,
        meta.elapsed_ms
    );
    Ok(OcrOutput {
        data: parsed.data,
        meta,
    })
}

/// Memvalidasi gambar (JPEG/PNG, ukuran & dimensi) lalu menjalankan PP-OCRv6 offline.
///
/// `permit` (slot antrean OCR) dipegang sampai inferensi benar-benar selesai, termasuk bila request
/// sudah timeout: inferensi yang sedang berjalan tidak bisa dibatalkan, jadi slotnya tetap terpakai.
pub async fn extract_ktp(
    image_bytes: Vec<u8>,
    max_image_bytes: usize,
    timeout: Duration,
    permit: OwnedSemaphorePermit,
) -> Result<OcrOutput, OcrError> {
    if image_bytes.is_empty() {
        return Err(OcrError::InvalidSize(
            "Uploaded image file is empty".to_string(),
        ));
    }
    if image_bytes.len() >= max_image_bytes {
        return Err(OcrError::TooLarge(format!(
            "File size {} bytes exceeds limit of {} bytes",
            image_bytes.len(),
            max_image_bytes
        )));
    }

    let started = Instant::now();
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        process(&image_bytes, started)
    });

    match tokio::time::timeout(timeout, task).await {
        Ok(joined) => joined.map_err(|e| OcrError::Internal(format!("Task OCR gagal: {}", e)))?,
        Err(_) => Err(OcrError::Timeout),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};

    fn block(text: &str, x: f32, y: f32, w: f32, h: f32, slope: f32) -> PositionedBlock {
        PositionedBlock {
            text: text.to_string(),
            score: Some(0.9),
            x_min: x,
            x_max: x + w,
            y_min: y,
            y_max: y + h,
            y_center: y + h / 2.0,
            height: h,
            slope,
        }
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(w, h, Rgb([255, 255, 255]));
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(img)
            .write_to(&mut out, ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn rows_are_grouped_and_ordered() {
        let blocks = vec![
            block("JOHN DOE", 200.0, 52.0, 200.0, 20.0, 0.0),
            block("NIK : 3171010101900001", 10.0, 10.0, 400.0, 20.0, 0.0),
            block("Nama :", 10.0, 50.0, 80.0, 20.0, 0.0),
        ];
        let rows = format_blocks_as_rows(blocks);
        let texts: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["NIK : 3171010101900001", "Nama : JOHN DOE"]);
    }

    #[test]
    fn deskew_keeps_tilted_rows_apart() {
        // Foto miring ~6°: ujung kanan baris 1 (y≈70) sejajar dengan awal baris 2 (y≈50).
        let slope = 0.1;
        let mut blocks = vec![
            block("Nama :", 10.0, 50.0 + slope * 10.0, 80.0, 20.0, slope),
            block("JOHN DOE", 600.0, 50.0 + slope * 600.0, 200.0, 20.0, slope),
            block(
                "Tempat/Tgl Lahir :",
                10.0,
                85.0 + slope * 10.0,
                300.0,
                20.0,
                slope,
            ),
            block("JAKARTA", 600.0, 85.0 + slope * 600.0, 200.0, 20.0, slope),
        ];
        deskew(&mut blocks);
        let rows = format_blocks_as_rows(blocks);
        let texts: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["Nama : JOHN DOE", "Tempat/Tgl Lahir : JAKARTA"]);
    }

    #[test]
    fn row_score_is_minimum_of_blocks() {
        let mut a = block("A", 0.0, 0.0, 50.0, 20.0, 0.0);
        let mut b = block("B", 60.0, 0.0, 50.0, 20.0, 0.0);
        a.score = Some(0.9);
        b.score = Some(0.7);
        let rows = format_blocks_as_rows(vec![a, b]);
        assert_eq!(rows[0].score, Some(0.7));
    }

    #[test]
    fn decode_rejects_non_image_and_small_images() {
        assert!(matches!(
            decode_image(b"not an image at all"),
            Err(OcrError::InvalidFormat(_))
        ));
        assert!(matches!(
            decode_image(&png(50, 50)),
            Err(OcrError::InvalidSize(_))
        ));
        let img = decode_image(&png(320, 200)).unwrap();
        assert_eq!((img.width(), img.height()), (320, 200));
    }

    #[test]
    fn confidence_locates_lines_including_snapped_values() {
        let data = KtpData {
            name: Some("JOHN DOE".into()),
            religion: Some("ISLAM".into()),
            birthday: Some("01-01-1990".into()),
            ..Default::default()
        };
        let lines = vec![
            OcrLine {
                text: "Nama : JOHN DOE".into(),
                score: Some(0.95),
            },
            OcrLine {
                text: "Agama : lSLAM".into(),
                score: Some(0.9),
            },
        ];
        let conf = field_confidence(&data, &lines, &["birthday"]);
        assert_eq!(conf.get("name"), Some(&0.95));
        // "LSLAM" vs "ISLAM": kemiripan 0.8 -> 0.9 * 0.8
        assert_eq!(conf.get("religion"), Some(&0.72));
        assert!(!conf.contains_key("birthday"));
    }

    #[tokio::test]
    async fn extract_validates_size_before_running_ocr() {
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
        let permit = sem.clone().try_acquire_owned().unwrap();
        let err = extract_ktp(vec![0; 2048], 1024, Duration::from_secs(1), permit)
            .await
            .unwrap_err();
        assert!(matches!(err, OcrError::TooLarge(_)));

        let permit = sem.clone().try_acquire_owned().unwrap();
        let err = extract_ktp(Vec::new(), 1024, Duration::from_secs(1), permit)
            .await
            .unwrap_err();
        assert!(matches!(err, OcrError::InvalidSize(_)));
    }
}
