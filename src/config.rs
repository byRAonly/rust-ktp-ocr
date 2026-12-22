//! Konfigurasi aplikasi dari environment variable, dibaca sekali saat startup.

use std::time::Duration;

/// Semua pengaturan runtime. Lihat `docs/api.md` bagian "Konfigurasi Environment".
#[derive(Debug, Clone)]
pub struct Config {
    /// Alamat bind server (`SERVER_HOST`). Bawaan `127.0.0.1` (hanya lokal); Docker memakai `0.0.0.0`.
    pub host: String,
    /// Port server di dalam proses/container (`SERVER_PORT`, bawaan 8080).
    pub port: u16,
    /// Daftar API key yang diterima (`API_KEY`, dipisah koma agar bisa rotasi). Kosong = auth mati.
    pub api_keys: Vec<String>,
    /// Batas request per menit per IP klien (`RATE_LIMIT_PER_MINUTE`, 0 = mati).
    pub rate_limit_per_minute: u32,
    /// Percayai header `X-Forwarded-For` untuk IP klien (`TRUST_PROXY`), hanya bila di belakang reverse proxy.
    pub trust_proxy: bool,
    /// Origin yang boleh mengakses lewat browser (`CORS_ALLOWED_ORIGINS`, dipisah koma). Kosong = CORS mati.
    pub cors_allowed_origins: Vec<String>,
    /// Tampilkan Swagger UI & OpenAPI JSON (`ENABLE_SWAGGER`, bawaan true).
    pub enable_swagger: bool,
    /// Catat IP klien, Referer, dan User-Agent di log akses (`LOG_CLIENT_IP`, bawaan false). Alamat IP termasuk
    /// data pribadi (UU 27/2022), jadi bawaannya tidak dicatat.
    pub log_client_ip: bool,
    /// Direktori model ONNX (`OCR_MODEL_DIR`).
    pub model_dir: String,
    /// Batas ukuran unggahan dalam byte (`MAX_IMAGE_MB`, bawaan 15).
    pub max_image_bytes: usize,
    /// Jumlah maksimum request OCR yang sedang diproses atau mengantre (`OCR_MAX_QUEUE`, bawaan 8).
    pub ocr_max_queue: usize,
    /// Batas waktu satu request OCR (`OCR_TIMEOUT_SECS`, bawaan 30).
    pub ocr_timeout: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 8080,
            api_keys: Vec::new(),
            rate_limit_per_minute: 60,
            trust_proxy: false,
            cors_allowed_origins: Vec::new(),
            enable_swagger: true,
            log_client_ip: false,
            model_dir: "/app/models/ppocrv6".to_string(),
            max_image_bytes: 15 * 1024 * 1024,
            ocr_max_queue: 8,
            ocr_timeout: Duration::from_secs(30),
        }
    }
}

fn parse_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_bool(name: &str, value: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        other => Err(format!("{name}: nilai boolean tidak valid '{other}'")),
    }
}

fn parse_num<T: std::str::FromStr>(name: &str, value: &str) -> Result<T, String> {
    value
        .trim()
        .parse()
        .map_err(|_| format!("{name}: angka tidak valid '{}'", value.trim()))
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Membaca konfigurasi dari fungsi lookup apa pun (dipakai test tanpa mengubah env proses).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut cfg = Config::default();
        let get = |key: &str| get(key).filter(|v| !v.trim().is_empty());

        if let Some(v) = get("SERVER_HOST") {
            cfg.host = v.trim().to_string();
        }
        if let Some(v) = get("SERVER_PORT") {
            cfg.port = parse_num("SERVER_PORT", &v)?;
        }
        if let Some(v) = get("API_KEY") {
            cfg.api_keys = parse_list(&v);
            if let Some(short) = cfg.api_keys.iter().find(|k| k.len() < 16) {
                return Err(format!(
                    "API_KEY: setiap key minimal 16 karakter (ada yang {} karakter)",
                    short.len()
                ));
            }
        }
        if let Some(v) = get("RATE_LIMIT_PER_MINUTE") {
            cfg.rate_limit_per_minute = parse_num("RATE_LIMIT_PER_MINUTE", &v)?;
        }
        if let Some(v) = get("TRUST_PROXY") {
            cfg.trust_proxy = parse_bool("TRUST_PROXY", &v)?;
        }
        if let Some(v) = get("CORS_ALLOWED_ORIGINS") {
            cfg.cors_allowed_origins = parse_list(&v);
        }
        if let Some(v) = get("ENABLE_SWAGGER") {
            cfg.enable_swagger = parse_bool("ENABLE_SWAGGER", &v)?;
        }
        if let Some(v) = get("LOG_CLIENT_IP") {
            cfg.log_client_ip = parse_bool("LOG_CLIENT_IP", &v)?;
        }
        if let Some(v) = get("OCR_MODEL_DIR") {
            cfg.model_dir = v.trim().to_string();
        }
        if let Some(v) = get("MAX_IMAGE_MB") {
            let mb: usize = parse_num("MAX_IMAGE_MB", &v)?;
            if mb == 0 || mb > 50 {
                return Err("MAX_IMAGE_MB: harus 1 sampai 50".to_string());
            }
            cfg.max_image_bytes = mb * 1024 * 1024;
        }
        if let Some(v) = get("OCR_MAX_QUEUE") {
            cfg.ocr_max_queue = parse_num("OCR_MAX_QUEUE", &v)?;
            if cfg.ocr_max_queue == 0 {
                return Err("OCR_MAX_QUEUE: minimal 1".to_string());
            }
        }
        if let Some(v) = get("OCR_TIMEOUT_SECS") {
            let secs: u64 = parse_num("OCR_TIMEOUT_SECS", &v)?;
            if secs == 0 {
                return Err("OCR_TIMEOUT_SECS: minimal 1".to_string());
            }
            cfg.ocr_timeout = Duration::from_secs(secs);
        }
        Ok(cfg)
    }

    pub fn auth_enabled(&self) -> bool {
        !self.api_keys.is_empty()
    }

    pub fn max_image_mb(&self) -> usize {
        self.max_image_bytes / (1024 * 1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(pairs: &[(&str, &str)]) -> Result<Config, String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn defaults_are_local_only_without_auth() {
        let c = cfg(&[]).unwrap();
        assert_eq!(c.host, "127.0.0.1");
        assert_eq!(c.port, 8080);
        assert!(!c.auth_enabled());
        assert_eq!(c.max_image_bytes, 15 * 1024 * 1024);
        assert!(c.enable_swagger);
        assert!(!c.log_client_ip);
    }

    #[test]
    fn parses_all_values() {
        let c = cfg(&[
            ("SERVER_HOST", "0.0.0.0"),
            ("SERVER_PORT", "9000"),
            ("API_KEY", "aaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbb"),
            ("RATE_LIMIT_PER_MINUTE", "0"),
            ("TRUST_PROXY", "true"),
            (
                "CORS_ALLOWED_ORIGINS",
                "https://a.example,https://b.example",
            ),
            ("ENABLE_SWAGGER", "off"),
            ("LOG_CLIENT_IP", "yes"),
            ("MAX_IMAGE_MB", "5"),
            ("OCR_MAX_QUEUE", "2"),
            ("OCR_TIMEOUT_SECS", "10"),
        ])
        .unwrap();
        assert_eq!(c.host, "0.0.0.0");
        assert_eq!(c.port, 9000);
        assert_eq!(c.api_keys.len(), 2);
        assert_eq!(c.rate_limit_per_minute, 0);
        assert!(c.trust_proxy);
        assert_eq!(c.cors_allowed_origins.len(), 2);
        assert!(!c.enable_swagger);
        assert!(c.log_client_ip);
        assert_eq!(c.max_image_mb(), 5);
        assert_eq!(c.ocr_max_queue, 2);
        assert_eq!(c.ocr_timeout, Duration::from_secs(10));
    }

    #[test]
    fn empty_values_fall_back_to_defaults() {
        let c = cfg(&[("API_KEY", "  "), ("SERVER_PORT", "")]).unwrap();
        assert!(!c.auth_enabled());
        assert_eq!(c.port, 8080);
    }

    #[test]
    fn rejects_invalid_values() {
        assert!(cfg(&[("SERVER_PORT", "abc")]).is_err());
        assert!(cfg(&[("API_KEY", "short")]).is_err());
        assert!(cfg(&[("ENABLE_SWAGGER", "maybe")]).is_err());
        assert!(cfg(&[("LOG_CLIENT_IP", "maybe")]).is_err());
        assert!(cfg(&[("MAX_IMAGE_MB", "0")]).is_err());
        assert!(cfg(&[("OCR_MAX_QUEUE", "0")]).is_err());
        assert!(cfg(&[("OCR_TIMEOUT_SECS", "0")]).is_err());
    }
}
