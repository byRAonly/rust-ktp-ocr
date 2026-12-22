use std::net::IpAddr;

use actix_cors::Cors;
use actix_web::http::{header, Method};
use actix_web::middleware::{Condition, Logger};
use actix_web::{web, App, HttpServer};
use local_ip_address::local_ip;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

mod app;
mod config;
mod docs;
mod handlers;
mod models;
mod security;
mod services;

use app::AppState;
use config::Config;
use docs::ApiDoc;
use services::ktp_ocr;

fn build_cors(origins: &[String]) -> Cors {
    origins
        .iter()
        .fold(Cors::default(), |cors, origin| cors.allowed_origin(origin))
        .allowed_methods([Method::GET, Method::POST])
        .allowed_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            header::HeaderName::from_static("x-api-key"),
        ])
        .max_age(3600)
}

/// Format log akses. Tanpa `LOG_CLIENT_IP`, IP klien, Referer, dan User-Agent tidak dicatat (data pribadi).
fn access_logger(log_client_ip: bool) -> Logger {
    if log_client_ip {
        Logger::default()
    } else {
        Logger::new("\"%r\" %s %b %T")
    }
}

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn log_startup(config: &Config) {
    let (host, port) = (config.host.as_str(), config.port);
    let shown = if host == "0.0.0.0" {
        local_ip()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string())
    } else {
        host.to_string()
    };
    log::info!("=========================================");
    log::info!("  🦀 Rust KTP OCR API Server Starting...");
    log::info!("=========================================");
    log::info!("  📡 Listening on   : http://{}:{}", host, port);
    if config.enable_swagger {
        log::info!(
            "  📘 Swagger UI     : http://{}:{}/swagger-ui/",
            shown,
            port
        );
    }
    log::info!(
        "  🔑 API key        : {}",
        if config.auth_enabled() {
            "aktif"
        } else {
            "MATI"
        }
    );
    log::info!(
        "  ⏱️  Rate limit     : {}",
        if config.rate_limit_per_minute > 0 {
            format!("{} request/menit per IP", config.rate_limit_per_minute)
        } else {
            "mati".to_string()
        }
    );
    log::info!(
        "  🧵 Antrean OCR    : {} slot, timeout {} s",
        config.ocr_max_queue,
        config.ocr_timeout.as_secs()
    );
    log::info!("=========================================");
    if !config.auth_enabled() && !is_loopback(host) {
        log::warn!(
            "⚠️  Server terbuka di jaringan ({host}) TANPA API key. Set API_KEY untuk deployment yang bisa diakses orang lain."
        );
    }
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    env_logger::init_from_env(env_logger::Env::new().default_filter_or("info"));

    let config = Config::from_env().map_err(|e| {
        log::error!("Konfigurasi tidak valid: {e}");
        std::io::Error::new(std::io::ErrorKind::InvalidInput, e)
    })?;
    log_startup(&config);

    // Muat model sebelum menerima request; bila gagal server tetap jalan, /api/v1/ready = 503.
    let model_dir = config.model_dir.clone();
    match web::block(move || ktp_ocr::init_engine(&model_dir)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => log::error!("❌ {e}"),
        Err(e) => log::error!("❌ Gagal memuat model: {e}"),
    }

    let bind = (config.host.clone(), config.port);
    let state = web::Data::new(AppState::new(config));
    let openapi = ApiDoc::openapi();

    HttpServer::new(move || {
        let cfg = &state.config;
        let swagger = cfg.enable_swagger.then(|| {
            SwaggerUi::new("/swagger-ui/{_:.*}").url("/api-docs/openapi.json", openapi.clone())
        });
        App::new()
            .app_data(state.clone())
            .wrap(Condition::new(
                !cfg.cors_allowed_origins.is_empty(),
                build_cors(&cfg.cors_allowed_origins),
            ))
            .wrap(access_logger(cfg.log_client_ip))
            .configure(|c| {
                if let Some(swagger) = swagger {
                    c.service(swagger);
                }
            })
            .configure(app::configure_api)
    })
    .bind(bind)?
    .run()
    .await
}
