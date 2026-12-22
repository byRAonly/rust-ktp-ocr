//! Dokumentasi OpenAPI/Swagger. Dipisah dari handler agar kode handler tetap bersih.
//! Fungsi di sini hanya "penanda" dokumentasi dan tidak pernah dipanggil.
#![allow(dead_code)]

use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::handlers::health::HealthResponse;
use crate::models::ocr::{CrossCheck, KtpData, KtpOcrResponse, KtpUploadForm, NikInfo, OcrMeta};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Rust KTP OCR API",
        description = "REST API OCR e-KTP Indonesia 100% offline menggunakan Rust + Actix-web + PP-OCRv6 ONNX.\n\n\
Bila server dijalankan dengan `API_KEY`, endpoint OCR wajib menyertakan header `X-API-Key` \
(atau `Authorization: Bearer <key>`). Klik **Authorize** untuk mengisinya.",
        license(name = "Apache-2.0")
    ),
    paths(health_check, readiness, scan_ktp),
    components(schemas(
        HealthResponse,
        KtpData,
        KtpOcrResponse,
        KtpUploadForm,
        OcrMeta,
        NikInfo,
        CrossCheck,
    )),
    modifiers(&SecurityAddon),
    tags(
        (name = "health", description = "Health check endpoints"),
        (name = "ocr", description = "OCR e-KTP Indonesia offline (PP-OCRv6)"),
    )
)]
pub struct ApiDoc;

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "api_key",
                SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::new("X-API-Key"))),
            );
        }
    }
}

/// Health check (liveness)
///
/// Selalu 200 selama server hidup. `modelLoaded` menunjukkan apakah model OCR siap.
#[utoipa::path(
    get,
    path = "/api/v1/health",
    tag = "health",
    responses(
        (status = 200, description = "Server hidup", body = HealthResponse)
    )
)]
fn health_check() {}

/// Readiness check
///
/// 200 bila model OCR sudah dimuat, 503 bila belum (untuk load balancer / orkestrator).
#[utoipa::path(
    get,
    path = "/api/v1/ready",
    tag = "health",
    responses(
        (status = 200, description = "Siap menerima request OCR", body = HealthResponse),
        (status = 503, description = "Model OCR belum siap", body = HealthResponse)
    )
)]
fn readiness() {}

/// OCR e-KTP Indonesia (offline PP-OCRv6)
///
/// Menerima upload gambar e-KTP (`jpeg`/`jpg`/`png`, ukuran di bawah `MAX_IMAGE_MB` (bawaan 15 MB),
/// dimensi 100×100 s.d. 4096×4096) melalui `multipart/form-data` (field `image`), menjalankan PP-OCRv6
/// secara offline, lalu mengembalikan field KTP beserta `meta` (keyakinan, dekode NIK, cek silang, peringatan).
#[utoipa::path(
    post,
    path = "/api/v1/ocr/ktp",
    tag = "ocr",
    request_body(content = KtpUploadForm, content_type = "multipart/form-data"),
    security(("api_key" = [])),
    responses(
        (status = 200, description = "OCR berhasil (code: SUCCESS)", body = KtpOcrResponse),
        (status = 400, description = "Request tidak valid: field `image` tidak ada, multipart rusak (IMAGE_INVALID_FORMAT), berkas kosong, atau dimensi di luar rentang (IMAGE_INVALID_SIZE)", body = KtpOcrResponse),
        (status = 401, description = "API key tidak ada / salah (code: UNAUTHORIZED)", body = KtpOcrResponse),
        (status = 413, description = "Berkas melebihi batas ukuran (code: IMAGE_INVALID_SIZE)", body = KtpOcrResponse),
        (status = 415, description = "Berkas bukan JPEG/PNG (code: IMAGE_INVALID_FORMAT)", body = KtpOcrResponse),
        (status = 422, description = "Gambar valid tetapi tidak ada field KTP terbaca (code: OCR_NO_RESULT)", body = KtpOcrResponse),
        (status = 429, description = "Terlalu banyak request (code: RATE_LIMITED, header Retry-After)", body = KtpOcrResponse),
        (status = 500, description = "Kesalahan internal server (code: INTERNAL_ERROR)", body = KtpOcrResponse),
        (status = 503, description = "Antrean OCR penuh (code: SERVER_BUSY, header Retry-After)", body = KtpOcrResponse),
        (status = 504, description = "OCR melewati batas waktu (code: OCR_TIMEOUT)", body = KtpOcrResponse)
    )
)]
fn scan_ktp() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openapi_version_follows_cargo_version() {
        let doc = ApiDoc::openapi();
        assert_eq!(doc.info.version, env!("CARGO_PKG_VERSION"));
    }
}
