use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use actix_web::body::MessageBody;
use actix_web::dev::{ServiceRequest, ServiceResponse};
use actix_web::http::header;
use actix_web::middleware::Next;
use actix_web::{web, Error, HttpResponse};
use uuid::Uuid;

use crate::app::AppState;
use crate::models::ocr::KtpOcrResponse;

const WINDOW: Duration = Duration::from_secs(60);
/// Bila jumlah IP yang dilacak melewati ini, entri yang jendelanya sudah lewat dibuang.
const PRUNE_THRESHOLD: usize = 10_000;

/// Rate limit jendela tetap (fixed window) per kunci (IP klien), disimpan di memori.
pub struct RateLimiter {
    limit: u32,
    windows: Mutex<HashMap<String, (Instant, u32)>>,
}

impl RateLimiter {
    /// `limit_per_minute = 0` berarti tidak dibatasi.
    pub fn new(limit_per_minute: u32) -> Self {
        Self {
            limit: limit_per_minute,
            windows: Mutex::new(HashMap::new()),
        }
    }

    pub fn enabled(&self) -> bool {
        self.limit > 0
    }

    /// `Ok(())` bila request boleh lewat, atau `Err(detik)` sampai jendela berikutnya dibuka.
    pub fn check(&self, key: &str, now: Instant) -> Result<(), u64> {
        if !self.enabled() {
            return Ok(());
        }
        let mut windows = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        if windows.len() > PRUNE_THRESHOLD {
            windows.retain(|_, (start, _)| now.duration_since(*start) < WINDOW);
        }
        let entry = windows.entry(key.to_string()).or_insert((now, 0));
        if now.duration_since(entry.0) >= WINDOW {
            *entry = (now, 0);
        }
        if entry.1 >= self.limit {
            let remaining = WINDOW.saturating_sub(now.duration_since(entry.0));
            return Err(remaining.as_secs().max(1));
        }
        entry.1 += 1;
        Ok(())
    }
}

/// Tolak request di atas batas per menit (429 + header `Retry-After`).
pub async fn rate_limit(
    req: ServiceRequest,
    next: Next<impl MessageBody + 'static>,
) -> Result<ServiceResponse<impl MessageBody>, Error> {
    let verdict = match req.app_data::<web::Data<AppState>>() {
        Some(state) if state.rate_limiter.enabled() => {
            let ip = super::client_ip(&req, &state.config);
            state.rate_limiter.check(&ip, Instant::now())
        }
        _ => Ok(()),
    };

    match verdict {
        Ok(()) => next
            .call(req)
            .await
            .map(ServiceResponse::map_into_left_body),
        Err(retry_after) => {
            let body = KtpOcrResponse::error(
                "RATE_LIMITED",
                Uuid::new_v4().simple().to_string(),
                "Too many requests, please retry later.",
                Some(format!("Retry after {retry_after} seconds")),
            );
            let response = HttpResponse::TooManyRequests()
                .insert_header((header::RETRY_AFTER, retry_after.to_string()))
                .json(body);
            Ok(req.into_response(response).map_into_right_body())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_per_key_and_resets_after_window() {
        let limiter = RateLimiter::new(2);
        let t0 = Instant::now();
        assert!(limiter.check("a", t0).is_ok());
        assert!(limiter.check("a", t0).is_ok());
        let retry = limiter
            .check("a", t0 + Duration::from_secs(10))
            .unwrap_err();
        assert_eq!(retry, 50);
        // kunci lain tidak terpengaruh
        assert!(limiter.check("b", t0).is_ok());
        // jendela baru
        assert!(limiter.check("a", t0 + WINDOW).is_ok());
    }

    #[test]
    fn zero_means_unlimited() {
        let limiter = RateLimiter::new(0);
        let t0 = Instant::now();
        for _ in 0..1000 {
            assert!(limiter.check("a", t0).is_ok());
        }
    }
}
