//! Authorize on the normal RustPan route, then hand the body to a trusted gateway.
use crate::{AppError, Result, pan_files::{self, FileAccess}, pan_statistics};
use axum::{Json, body::Body, http::{HeaderMap, StatusCode, header}, response::Response};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;

const HANDOFF_SECONDS: i64 = 20;
const REPORT_SECONDS: i64 = 2 * 60 * 60;

#[derive(Clone)]
pub(crate) struct Handoff;

#[derive(Deserialize, Serialize)]
struct Ticket {
    file: String,
    path: String,
    owner: i64,
    inline: bool,
    key: String,
    size: u64,
    offset: u64,
    length: u64,
    partial: bool,
    expires: i64,
    ip: Option<std::net::IpAddr>,
    referer: Option<String>,
    content_type: String,
    content_disposition: String,
    etag: String,
    csp: String,
}

fn secret() -> Option<Vec<u8>> {
    let value = crate::env("RUSTPAN_REGIONAL_SIGNING_KEY", "");
    if value.len() != 64 { return None; }
    hex::decode(value).ok()
}

pub(crate) fn requested(headers: &HeaderMap) -> bool {
    let expected = crate::env("RUSTPAN_REGIONAL_GATE_KEY", "");
    let actual = headers.get("x-rustpan-regional-gate").map(|v| v.as_bytes()).unwrap_or_default();
    expected.len() == 64 && bool::from(expected.as_bytes().ct_eq(actual))
}

pub(crate) fn handoff(
    file: &FileAccess, headers: &HeaderMap, inline: bool, etag: String,
    offset: u64, length: u64, partial: bool,
) -> Option<Response> {
    let key = secret()?;
    let raw_path = headers.get("x-rustpan-regional-path")?.to_str().ok()?;
    let path = raw_path.split(['&', '?']).next()?;
    if !path.starts_with('/') || path.len() > 220 { return None; }
    let name = percent_encoding::utf8_percent_encode(&file.name, percent_encoding::NON_ALPHANUMERIC);
    let disposition = if inline { "inline" } else { "attachment" };
    let ticket = Ticket {
        file: file.file_id.clone(), path: path.into(), owner: file.user_id.unwrap_or(0), inline,
        key: file.object_path.clone(), size: u64::try_from(file.byte_size).ok()?, offset, length, partial,
        expires: chrono::Utc::now().timestamp() + HANDOFF_SECONDS,
        ip: headers.get("x-rustpan-regional-client").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()),
        referer: headers.get(header::REFERER).and_then(|v| v.to_str().ok())
            .and_then(|v| reqwest::Url::parse(v).ok()).map(|v| v.origin().ascii_serialization()),
        content_type: if inline { pan_files::safe_media_type(&file.extension).into() } else { "application/octet-stream".into() },
        content_disposition: format!("{disposition}; filename=\"download\"; filename*=UTF-8''{name}"),
        etag, csp: pan_files::content_csp(inline, &file.extension).into(),
    };
    let payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&ticket).ok()?);
    let signature = crate::pan_storage::hmac(&key, payload.as_bytes());
    let token = format!("{}.{}", payload, hex::encode(signature));
    let mut response = Response::builder().status(StatusCode::ACCEPTED)
        .header(header::CACHE_CONTROL, "private, no-store")
        .header("cdn-cache-control", "private, no-store")
        .header("x-rustpan-regional-ticket", token)
        .body(Body::empty()).ok()?;
    response.extensions_mut().insert(Handoff);
    Some(response)
}

#[derive(Deserialize)]
pub(crate) struct TransferReport {
    bytes: u64,
    complete: bool,
    elapsed_ms: u32,
}

pub(crate) async fn report(headers: HeaderMap, Json(report): Json<TransferReport>) -> Result<StatusCode> {
    let key = secret().ok_or_else(AppError::missing)?;
    let token = headers.get("x-rustpan-regional-ticket").and_then(|v| v.to_str().ok()).ok_or_else(AppError::missing)?;
    let (payload, signature) = token.split_once('.').ok_or_else(AppError::missing)?;
    let signature = hex::decode(signature).map_err(|_| AppError::missing())?;
    let expected = crate::pan_storage::hmac(&key, payload.as_bytes());
    if !bool::from(expected.as_slice().ct_eq(&signature)) { return Err(AppError::missing()); }
    let data = URL_SAFE_NO_PAD.decode(payload).map_err(|_| AppError::missing())?;
    let ticket: Ticket = serde_json::from_slice(&data).map_err(|_| AppError::missing())?;
    let now = chrono::Utc::now().timestamp();
    if ticket.expires < now - REPORT_SECONDS || ticket.expires > now + HANDOFF_SECONDS
        || report.bytes > ticket.length || (report.complete && report.bytes != ticket.length) {
        return Err(AppError::bad("传输统计无效"));
    }
    let event = pan_statistics::EdgeDelivery {
        owner: ticket.owner, bytes: i64::try_from(report.bytes).map_err(|_| AppError::bad("传输统计无效"))?,
        ip: ticket.ip, referer: ticket.referer, complete: report.complete, elapsed_ms: report.elapsed_ms,
    };
    pan_statistics::report_delivery(event, ticket.file, &ticket.path, ticket.inline, if ticket.partial { 206 } else { 200 });
    Ok(StatusCode::NO_CONTENT)
}
