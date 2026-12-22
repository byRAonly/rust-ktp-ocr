//! Perakitan route & middleware, dipakai bersama oleh `main.rs` dan integration test.

use std::sync::Arc;

use actix_web::http::header;
use actix_web::middleware::{from_fn, DefaultHeaders};
use actix_web::web;
use tokio::sync::Semaphore;

use crate::config::Config;
use crate::handlers::{health, ocr};
use crate::security::api_key;
use crate::security::rate_limit::{self, RateLimiter};

/// State bersama untuk semua worker.
pub struct AppState {
    pub config: Config,
    /// Slot request OCR (sedang diproses + mengantre). Penuh -> 503 SERVER_BUSY.
    pub ocr_slots: Arc<Semaphore>,
    pub rate_limiter: RateLimiter,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        Self {
            ocr_slots: Arc::new(Semaphore::new(config.ocr_max_queue)),
            rate_limiter: RateLimiter::new(config.rate_limit_per_minute),
            config,
        }
    }
}

/// Route `/api/v1/*`.
///
/// - `/health`, `/ready`: terbuka (untuk monitoring).
/// - `/ocr/*`: rate limit (luar, menghitung juga percobaan tanpa key) lalu API key (dalam).
/// - Semua respons API: `Cache-Control: no-store` (data pribadi tidak boleh disimpan cache
///   browser/proxy) dan `X-Content-Type-Options: nosniff`.
pub fn configure_api(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api/v1")
            .wrap(
                DefaultHeaders::new()
                    .add((header::CACHE_CONTROL, "no-store"))
                    .add((header::X_CONTENT_TYPE_OPTIONS, "nosniff")),
            )
            .service(health::health_check)
            .service(health::readiness)
            .service(
                web::scope("/ocr")
                    .wrap(from_fn(api_key::require_api_key))
                    .wrap(from_fn(rate_limit::rate_limit))
                    .service(ocr::scan_ktp),
            ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::{test, App};
    use serde_json::Value;
    use std::collections::HashMap;

    const KEY: &str = "test-key-0123456789";
    const BOUNDARY: &str = "XBOUNDARYX";

    fn config(pairs: &[(&str, &str)]) -> Config {
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        Config::from_lookup(|k| map.get(k).map(|v| v.to_string())).unwrap()
    }

    fn multipart(field: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
        let mut out = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"ktp.jpg\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .into_bytes();
        out.extend_from_slice(body);
        out.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        out
    }

    fn ocr_request(body: Vec<u8>) -> test::TestRequest {
        test::TestRequest::post()
            .uri("/api/v1/ocr/ktp")
            .insert_header((
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            ))
            .set_payload(body)
    }

    macro_rules! app {
        ($cfg:expr) => {
            test::init_service(
                App::new()
                    .app_data(web::Data::new(AppState::new($cfg)))
                    .configure(configure_api),
            )
            .await
        };
    }

    async fn json(resp: actix_web::dev::ServiceResponse) -> Value {
        serde_json::from_slice(&test::read_body(resp).await).unwrap()
    }

    #[actix_web::test]
    async fn health_is_open_and_not_cached() {
        let app = app!(config(&[("API_KEY", KEY)]));
        let resp = test::call_service(
            &app,
            test::TestRequest::get().uri("/api/v1/health").to_request(),
        )
        .await;
        assert_eq!(resp.status(), 200);
        assert_eq!(
            resp.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store"
        );
        let body = json(resp).await;
        assert_eq!(body["modelLoaded"], false);

        let resp = test::call_service(
            &app,
            test::TestRequest::get().uri("/api/v1/ready").to_request(),
        )
        .await;
        assert_eq!(resp.status(), 503);
    }

    #[actix_web::test]
    async fn ocr_requires_api_key_when_configured() {
        let app = app!(config(&[("API_KEY", KEY)]));
        let body = || multipart("image", "image/png", b"abc");

        let resp = test::call_service(&app, ocr_request(body()).to_request()).await;
        assert_eq!(resp.status(), 401);
        assert_eq!(
            resp.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store"
        );
        assert_eq!(json(resp).await["code"], "UNAUTHORIZED");

        let wrong = ocr_request(body()).insert_header(("X-API-Key", "wrong-key-0123456789"));
        let resp = test::call_service(&app, wrong.to_request()).await;
        assert_eq!(resp.status(), 401);

        // Key benar -> lolos auth, lalu gagal validasi format (bukan 401).
        let ok = ocr_request(body()).insert_header(("X-API-Key", KEY));
        let resp = test::call_service(&app, ok.to_request()).await;
        assert_eq!(resp.status(), 415);

        let bearer =
            ocr_request(body()).insert_header((header::AUTHORIZATION, format!("Bearer {KEY}")));
        let resp = test::call_service(&app, bearer.to_request()).await;
        assert_eq!(resp.status(), 415);
    }

    #[actix_web::test]
    async fn ocr_is_open_without_api_key_config() {
        let app = app!(config(&[]));
        let resp = test::call_service(
            &app,
            ocr_request(multipart("image", "image/png", b"abc")).to_request(),
        )
        .await;
        assert_eq!(resp.status(), 415);
        assert_eq!(json(resp).await["code"], "IMAGE_INVALID_FORMAT");
    }

    #[actix_web::test]
    async fn validation_errors_map_to_status_codes() {
        let app = app!(config(&[("MAX_IMAGE_MB", "1")]));

        let resp = test::call_service(
            &app,
            ocr_request(multipart("other", "image/png", b"abc")).to_request(),
        )
        .await;
        assert_eq!(resp.status(), 400);
        assert_eq!(json(resp).await["code"], "IMAGE_INVALID_FORMAT");

        let resp = test::call_service(
            &app,
            ocr_request(multipart("image", "image/gif", b"GIF89a")).to_request(),
        )
        .await;
        assert_eq!(resp.status(), 415);

        let resp = test::call_service(
            &app,
            ocr_request(multipart("image", "image/png", b"")).to_request(),
        )
        .await;
        assert_eq!(resp.status(), 400);
        assert_eq!(json(resp).await["code"], "IMAGE_INVALID_SIZE");

        let big = vec![0u8; 1024 * 1024 + 10];
        let resp = test::call_service(
            &app,
            ocr_request(multipart("image", "image/png", &big)).to_request(),
        )
        .await;
        assert_eq!(resp.status(), 413);
        let body = json(resp).await;
        assert_eq!(body["code"], "IMAGE_INVALID_SIZE");
        assert!(body["message"].as_str().unwrap().contains("less than 1M"));
        assert!(body.get("meta").is_none());
    }

    #[actix_web::test]
    async fn rate_limit_returns_429_with_retry_after() {
        let app = app!(config(&[("RATE_LIMIT_PER_MINUTE", "2")]));
        let send = || {
            ocr_request(multipart("image", "image/png", b"abc"))
                .peer_addr("10.0.0.1:1234".parse().unwrap())
                .to_request()
        };
        assert_eq!(test::call_service(&app, send()).await.status(), 415);
        assert_eq!(test::call_service(&app, send()).await.status(), 415);
        let resp = test::call_service(&app, send()).await;
        assert_eq!(resp.status(), 429);
        assert!(resp.headers().contains_key(header::RETRY_AFTER));
        assert_eq!(json(resp).await["code"], "RATE_LIMITED");

        // IP lain punya jatah sendiri.
        let other = ocr_request(multipart("image", "image/png", b"abc"))
            .peer_addr("10.0.0.2:1234".parse().unwrap())
            .to_request();
        assert_eq!(test::call_service(&app, other).await.status(), 415);
    }

    #[actix_web::test]
    async fn forwarded_for_is_ignored_unless_proxy_trusted() {
        let app = app!(config(&[("RATE_LIMIT_PER_MINUTE", "1")]));
        let send = |xff: &str| {
            ocr_request(multipart("image", "image/png", b"abc"))
                .peer_addr("10.0.0.1:1234".parse().unwrap())
                .insert_header(("X-Forwarded-For", xff.to_string()))
                .to_request()
        };
        assert_eq!(
            test::call_service(&app, send("1.1.1.1")).await.status(),
            415
        );
        // Mengganti X-Forwarded-For tidak bisa dipakai untuk lolos rate limit.
        assert_eq!(
            test::call_service(&app, send("2.2.2.2")).await.status(),
            429
        );
    }

    #[actix_web::test]
    async fn busy_when_queue_full() {
        let state = web::Data::new(AppState::new(config(&[("OCR_MAX_QUEUE", "1")])));
        let _held = state.ocr_slots.clone().try_acquire_owned().unwrap();
        let app =
            test::init_service(App::new().app_data(state.clone()).configure(configure_api)).await;
        let resp = test::call_service(
            &app,
            ocr_request(multipart("image", "image/png", b"abc")).to_request(),
        )
        .await;
        assert_eq!(resp.status(), 503);
        assert_eq!(json(resp).await["code"], "SERVER_BUSY");
    }
}
