//! Middleware keamanan: API key dan rate limit per IP klien.

pub mod api_key;
pub mod rate_limit;

use actix_web::dev::ServiceRequest;

use crate::config::Config;

/// IP klien untuk rate limit. `X-Forwarded-For`/`Forwarded` hanya dipercaya bila `TRUST_PROXY=true`,
/// karena header itu bisa diisi sembarang oleh klien.
pub fn client_ip(req: &ServiceRequest, config: &Config) -> String {
    let from_header = if config.trust_proxy {
        req.connection_info()
            .realip_remote_addr()
            .map(|s| s.to_string())
    } else {
        None
    };
    from_header
        .or_else(|| req.peer_addr().map(|a| a.ip().to_string()))
        .unwrap_or_else(|| "unknown".to_string())
}
