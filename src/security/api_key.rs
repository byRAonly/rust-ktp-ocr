use actix_web::body::MessageBody;
use actix_web::dev::{ServiceRequest, ServiceResponse};
use actix_web::http::header;
use actix_web::middleware::Next;
use actix_web::{web, Error, HttpResponse};
use uuid::Uuid;

use crate::app::AppState;
use crate::models::ocr::KtpOcrResponse;

pub const API_KEY_HEADER: &str = "X-API-Key";

/// Perbandingan waktu-konstan: lama eksekusi tidak bergantung pada posisi karakter pertama yang beda.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(x ^ y);
    }
    diff == 0
}

/// Semua key dibandingkan (tanpa berhenti di yang pertama cocok) agar waktu respons tidak membocorkan
/// key mana yang cocok.
pub fn is_valid_key(provided: &str, keys: &[String]) -> bool {
    keys.iter().fold(false, |found, key| {
        found | constant_time_eq(provided.as_bytes(), key.as_bytes())
    })
}

/// Key dari header `X-API-Key`, atau `Authorization: Bearer <key>`.
fn provided_key(req: &ServiceRequest) -> Option<String> {
    let headers = req.headers();
    if let Some(v) = headers.get(API_KEY_HEADER).and_then(|v| v.to_str().ok()) {
        return Some(v.trim().to_string());
    }
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "))
        })
        .map(|v| v.trim().to_string())
}

/// Tolak request tanpa API key yang valid (401). Tidak aktif bila `API_KEY` tidak diset.
pub async fn require_api_key(
    req: ServiceRequest,
    next: Next<impl MessageBody + 'static>,
) -> Result<ServiceResponse<impl MessageBody>, Error> {
    let keys = req
        .app_data::<web::Data<AppState>>()
        .map(|s| s.config.api_keys.clone())
        .unwrap_or_default();

    if keys.is_empty() {
        return next
            .call(req)
            .await
            .map(ServiceResponse::map_into_left_body);
    }
    if provided_key(&req).is_some_and(|k| is_valid_key(&k, &keys)) {
        return next
            .call(req)
            .await
            .map(ServiceResponse::map_into_left_body);
    }

    let body = KtpOcrResponse::error(
        "UNAUTHORIZED",
        Uuid::new_v4().simple().to_string(),
        "Missing or invalid API key. Send it in the X-API-Key header.",
        None,
    );
    let response = HttpResponse::Unauthorized()
        .insert_header((header::WWW_AUTHENTICATE, "ApiKey header=\"X-API-Key\""))
        .json(body);
    Ok(req.into_response(response).map_into_right_body())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_keys() {
        let keys = vec![
            "aaaaaaaaaaaaaaaa".to_string(),
            "bbbbbbbbbbbbbbbb".to_string(),
        ];
        assert!(is_valid_key("aaaaaaaaaaaaaaaa", &keys));
        assert!(is_valid_key("bbbbbbbbbbbbbbbb", &keys));
        assert!(!is_valid_key("aaaaaaaaaaaaaaa", &keys));
        assert!(!is_valid_key("aaaaaaaaaaaaaaaaa", &keys));
        assert!(!is_valid_key("", &keys));
        assert!(!is_valid_key("anything", &[]));
    }
}
