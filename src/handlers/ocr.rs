use actix_multipart::{Field, Multipart};
use actix_web::{http::StatusCode, post, web, HttpResponse};
use futures_util::TryStreamExt;
use uuid::Uuid;

use crate::app::AppState;
use crate::models::ocr::KtpOcrResponse;
use crate::services::ktp_ocr::{self, OcrError, OcrOutput, MAX_DIMENSION, MIN_DIMENSION};

// Dokumentasi Swagger untuk handler ini ada di `docs.rs`.

const MSG_INVALID_FORMAT: &str = "Invalid image format, image format should be one of jpeg/jpg/png, and request content type should be image/jpeg or image/png";
const MSG_NO_RESULT: &str =
    "OCR check failed, unable to find any ktp field in the uploaded picture";
const MSG_TIMEOUT: &str =
    "OCR processing took too long, please retry with a smaller or clearer image";
const MSG_BUSY: &str = "Server is busy processing other images, please retry shortly";

fn invalid_size_message(max_mb: usize) -> String {
    format!(
        "Invalid image size, max image size should be less than {max_mb}M, and image dimension should be between {MIN_DIMENSION} * {MIN_DIMENSION} and {MAX_DIMENSION} * {MAX_DIMENSION}"
    )
}

fn build_error_response(
    status: StatusCode,
    code: &str,
    transaction_id: String,
    message: &str,
    extra: Option<String>,
) -> HttpResponse {
    HttpResponse::build(status).json(KtpOcrResponse::error(code, transaction_id, message, extra))
}

fn validate_part_content_type(field: &Field) -> Result<(), OcrError> {
    let Some(ct) = field.content_type() else {
        return Ok(());
    };
    let mime = ct.essence_str().to_lowercase();
    let allowed = matches!(
        mime.as_str(),
        "image/jpeg" | "image/jpg" | "image/png" | "application/octet-stream"
    );
    if allowed {
        Ok(())
    } else {
        Err(OcrError::InvalidFormat(format!(
            "Unsupported content-type '{}'",
            mime
        )))
    }
}

async fn read_image_field(field: &mut Field, max_bytes: usize) -> Result<Vec<u8>, OcrError> {
    let mut buffer = Vec::new();
    while let Some(chunk_res) = field.try_next().await.transpose() {
        let chunk = chunk_res
            .map_err(|e| OcrError::BadRequest(format!("Failed to read image stream: {}", e)))?;
        if buffer.len() + chunk.len() >= max_bytes {
            return Err(OcrError::TooLarge(format!(
                "File size exceeds {} MB limit",
                max_bytes / (1024 * 1024)
            )));
        }
        buffer.extend_from_slice(&chunk);
    }
    Ok(buffer)
}

async fn extract_image_from_multipart(
    payload: &mut Multipart,
    max_bytes: usize,
) -> Result<Vec<u8>, OcrError> {
    while let Some(item) = payload.try_next().await.transpose() {
        let mut field = item.map_err(|e| {
            OcrError::BadRequest(format!("Failed to read multipart payload: {}", e))
        })?;

        let field_name = field
            .content_disposition()
            .and_then(|cd| cd.get_name())
            .unwrap_or("");

        if field_name == "image" || field_name == "file" {
            validate_part_content_type(&field)?;
            let bytes = read_image_field(&mut field, max_bytes).await?;
            if bytes.is_empty() {
                return Err(OcrError::InvalidSize(
                    "Uploaded image file is empty".to_string(),
                ));
            }
            return Ok(bytes);
        }
    }

    Err(OcrError::BadRequest(
        "Missing multipart field 'image'".to_string(),
    ))
}

fn ocr_result_to_response(
    transaction_id: String,
    result: Result<OcrOutput, OcrError>,
    max_mb: usize,
) -> HttpResponse {
    let size_msg = || invalid_size_message(max_mb);
    match result {
        Ok(OcrOutput { data, meta }) => HttpResponse::Ok().json(KtpOcrResponse {
            code: "SUCCESS".to_string(),
            transaction_id,
            message: "OK".to_string(),
            data: Some(data),
            extra: None,
            meta: Some(meta),
        }),
        Err(OcrError::BadRequest(detail)) => build_error_response(
            StatusCode::BAD_REQUEST,
            "IMAGE_INVALID_FORMAT",
            transaction_id,
            MSG_INVALID_FORMAT,
            Some(detail),
        ),
        Err(OcrError::InvalidFormat(detail)) => build_error_response(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "IMAGE_INVALID_FORMAT",
            transaction_id,
            MSG_INVALID_FORMAT,
            Some(detail),
        ),
        Err(OcrError::InvalidSize(detail)) => build_error_response(
            StatusCode::BAD_REQUEST,
            "IMAGE_INVALID_SIZE",
            transaction_id,
            &size_msg(),
            Some(detail),
        ),
        Err(OcrError::TooLarge(detail)) => build_error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "IMAGE_INVALID_SIZE",
            transaction_id,
            &size_msg(),
            Some(detail),
        ),
        Err(OcrError::NoResult) => build_error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "OCR_NO_RESULT",
            transaction_id,
            MSG_NO_RESULT,
            None,
        ),
        Err(OcrError::Timeout) => {
            log::warn!("OCR timeout [{}]", transaction_id);
            build_error_response(
                StatusCode::GATEWAY_TIMEOUT,
                "OCR_TIMEOUT",
                transaction_id,
                MSG_TIMEOUT,
                None,
            )
        }
        Err(OcrError::Internal(detail)) => {
            log::error!("OCR internal error [{}]: {}", transaction_id, detail);
            build_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "INTERNAL_ERROR",
                transaction_id,
                "Internal server error",
                None,
            )
        }
    }
}

#[post("/ktp")]
pub async fn scan_ktp(state: web::Data<AppState>, mut payload: Multipart) -> HttpResponse {
    let transaction_id = Uuid::new_v4().simple().to_string();
    let config = &state.config;

    // Ambil slot antrean dulu: bila penuh, tolak segera tanpa membaca unggahan.
    let Ok(permit) = state.ocr_slots.clone().try_acquire_owned() else {
        return HttpResponse::ServiceUnavailable()
            .insert_header(("Retry-After", "5"))
            .json(KtpOcrResponse::error(
                "SERVER_BUSY",
                transaction_id,
                MSG_BUSY,
                None,
            ));
    };

    let result = match extract_image_from_multipart(&mut payload, config.max_image_bytes).await {
        Ok(bytes) => {
            ktp_ocr::extract_ktp(bytes, config.max_image_bytes, config.ocr_timeout, permit).await
        }
        Err(err) => Err(err),
    };
    ocr_result_to_response(transaction_id, result, config.max_image_mb())
}
