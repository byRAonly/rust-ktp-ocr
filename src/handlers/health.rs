use actix_web::{get, HttpResponse, Responder};
use chrono::Utc;
use serde::Serialize;
use utoipa::ToSchema;

use crate::services::ktp_ocr;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HealthResponse {
    /// `ok` bila model siap, `degraded` bila server hidup tetapi model gagal dimuat
    pub status: String,
    pub message: String,
    pub timestamp: String,
    pub version: String,
    /// Model OCR sudah dimuat dan siap menerima request
    pub model_loaded: bool,
}

fn health_body() -> HealthResponse {
    let ready = ktp_ocr::engine_ready();
    HealthResponse {
        status: if ready { "ok" } else { "degraded" }.to_string(),
        message: if ready {
            "Server berjalan dengan baik 🦀"
        } else {
            "Server berjalan, tetapi model OCR belum siap"
        }
        .to_string(),
        timestamp: Utc::now().to_rfc3339(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        model_loaded: ready,
    }
}

/// Liveness: selalu 200 selama proses hidup (dokumentasi Swagger ada di `docs.rs`)
#[get("/health")]
pub async fn health_check() -> impl Responder {
    HttpResponse::Ok().json(health_body())
}

/// Readiness: 200 bila model siap, 503 bila belum (untuk load balancer / orkestrator)
#[get("/ready")]
pub async fn readiness() -> impl Responder {
    let body = health_body();
    if body.model_loaded {
        HttpResponse::Ok().json(body)
    } else {
        HttpResponse::ServiceUnavailable().json(body)
    }
}
