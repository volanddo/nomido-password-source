//! Local loopback HTTP proxy (`127.0.0.1:{ROCKET_PORT}`), strict path
//! allowlist, header sanitiser, and deterministic synthetic client IPv6
//! generator for the Nomidocloud hub WebRTC tunnel.

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr},
    sync::Arc,
    time::Duration,
};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::CONFIG;

use super::chunking::{WebRtcRequest, WebRtcResponse, frame_response_json};

pub const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(30);
pub const MAX_IN_FLIGHT_PER_CHANNEL: usize = 8;
pub const DEFAULT_MAX_BODY_BYTES: usize = 525 * 1024 * 1024;
pub const ALLOWED_PATH_PREFIXES: &[&str] = &["/api/", "/identity/", "/icons/", "/attachments/"];
pub const ALLOWED_EXACT_PATHS: &[&str] = &["/alive", "/app-id.json"];

const STRIPPED_REQUEST_HEADERS: &[&str] = &[
    "host", "connection", "content-length", "x-real-ip", "x-forwarded-for",
    "x-forwarded-proto", "x-forwarded-host", "forwarded", "x-webrtc-tunnel",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathDecision {
    Allow(String),
    NotificationsUnsupported,
    Forbidden,
}

/// Validates and classifies an incoming tunnel request path against the strict
/// allowlist while rejecting raw or percent-encoded traversal and control bytes.
#[must_use]
pub fn classify_path(raw: &str) -> PathDecision {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || !trimmed.starts_with('/')
        || trimmed.starts_with("//")
        || trimmed.contains(['\\', '\0', '\r', '\n'])
    {
        return PathDecision::Forbidden;
    }
    let path_only = trimmed.split_once('?').map_or(trimmed, |(p, _)| p);
    let Ok(decoded_cow) = percent_encoding::percent_decode_str(path_only).decode_utf8() else {
        return PathDecision::Forbidden;
    };
    let decoded = decoded_cow.as_ref();
    if decoded.starts_with("//")
        || decoded.contains(['\\', '\0', '\r', '\n'])
        || has_dot_segment(path_only)
        || has_dot_segment(decoded)
    {
        return PathDecision::Forbidden;
    }
    if is_notifications_path(path_only) || is_notifications_path(decoded) {
        return PathDecision::NotificationsUnsupported;
    }
    if ALLOWED_EXACT_PATHS.contains(&path_only)
        || ALLOWED_PATH_PREFIXES.iter().any(|prefix| path_only.starts_with(prefix))
    {
        return PathDecision::Allow(trimmed.to_owned());
    }
    PathDecision::Forbidden
}

fn has_dot_segment(path: &str) -> bool {
    path.split('/').any(|seg| seg == "." || seg == "..")
}

fn is_notifications_path(path: &str) -> bool {
    path == "/notifications" || path.starts_with("/notifications/")
}

/// Derives a deterministic RFC 4193 `fd4e:6d64::/32` IPv6 address from `client_id`
/// so Vaultwarden rate limits isolate individual tunnel peers without trusting client IPs.
#[must_use]
pub fn synthetic_client_ip(client_id: Uuid) -> IpAddr {
    let digest = ring::digest::digest(&ring::digest::SHA256, client_id.as_bytes());
    let mut octets = [0u8; 16];
    octets[..4].copy_from_slice(&[0xfd, 0x4e, 0x6d, 0x64]);
    octets[4..16].copy_from_slice(&digest.as_ref()[..12]);
    IpAddr::V6(Ipv6Addr::from(octets))
}

/// Computes the maximum tunnel request body size in bytes from Vaultwarden's
/// `user_attachment_limit` and `org_attachment_limit` (configured in KB),
/// clamped to `DEFAULT_MAX_BODY_BYTES`.
#[must_use]
pub fn configured_max_body_bytes(user_limit_kb: Option<i64>, org_limit_kb: Option<i64>) -> usize {
    let side_bytes = |limit_kb: Option<i64>| -> usize {
        match limit_kb {
            Some(kb) if kb > 0 => usize::try_from(kb)
                .unwrap_or(usize::MAX)
                .saturating_mul(1024)
                .min(DEFAULT_MAX_BODY_BYTES),
            _ => DEFAULT_MAX_BODY_BYTES,
        }
    };
    side_bytes(user_limit_kb).max(side_bytes(org_limit_kb))
}

#[derive(Clone)]
pub struct TunnelProxy {
    local_base_url: String,
    http_client: reqwest::Client,
    max_body_bytes: usize,
}

impl TunnelProxy {
    #[must_use]
    pub fn new(local_base_url: &str) -> Self {
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            drop(rustls::crypto::ring::default_provider().install_default());
        }
        let http_client = reqwest::Client::builder()
            .timeout(UPSTREAM_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            local_base_url: local_base_url.trim_end_matches('/').to_owned(),
            http_client,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
        }
    }

    #[must_use]
    pub fn for_rocket_port(port: u16, basepath: &str) -> Self {
        let trimmed = basepath.trim().trim_matches('/');
        let base_url = if trimmed.is_empty() {
            format!("http://127.0.0.1:{port}")
        } else {
            format!("http://127.0.0.1:{port}/{trimmed}")
        };
        let max_body = configured_max_body_bytes(CONFIG.user_attachment_limit(), CONFIG.org_attachment_limit());
        Self::new(&base_url).with_max_body_bytes(max_body)
    }

    #[must_use]
    pub fn with_max_body_bytes(mut self, max_body_bytes: usize) -> Self {
        self.max_body_bytes = max_body_bytes;
        self
    }

    #[must_use]
    pub fn max_in_flight_semaphore() -> Arc<Semaphore> {
        Arc::new(Semaphore::new(MAX_IN_FLIGHT_PER_CHANNEL))
    }

    pub async fn dispatch_request(&self, req: WebRtcRequest, client_id: Uuid) -> WebRtcResponse {
        let safe_path = match classify_path(&req.path) {
            PathDecision::Allow(path) => path,
            PathDecision::NotificationsUnsupported => {
                return WebRtcResponse::error(&req.id, 404, "TUNNEL_NOTIFICATIONS_UNSUPPORTED");
            }
            PathDecision::Forbidden => {
                return WebRtcResponse::error(&req.id, 403, "TUNNEL_PATH_FORBIDDEN");
            }
        };
        let Some(method) = parse_allowed_method(&req.method) else {
            return WebRtcResponse::error(&req.id, 405, "METHOD_NOT_ALLOWED");
        };
        let (body_bytes, is_json_body) = match self.extract_request_body(&req) {
            Ok(extracted) => extracted,
            Err(resp) => return *resp,
        };
        let headers = match build_sanitized_headers(&req.headers, client_id, is_json_body) {
            Ok(map) => map,
            Err(msg) => return WebRtcResponse::error(&req.id, 400, msg),
        };
        let url = format!("{}{}", self.local_base_url, safe_path);
        let mut builder = self.http_client.request(method.clone(), &url).headers(headers);
        if let Some(bytes) = body_bytes {
            builder = builder.body(bytes);
        }
        let upstream = match builder.send().await {
            Ok(resp) => resp,
            Err(err) => {
                warn!("Tunnel proxy upstream failure for {method} {safe_path}: {err}");
                return WebRtcResponse::error(&req.id, 502, format!("UPSTREAM_ERROR: {err}"));
            }
        };
        build_proxy_response(&req.id, upstream).await
    }

    pub async fn handle_raw_message_frames(&self, raw: &str, client_id: Uuid) -> Vec<String> {
        let response = match serde_json::from_str::<WebRtcRequest>(raw) {
            Ok(req) => self.dispatch_request(req, client_id).await,
            Err(err) => {
                let fallback_id = serde_json::from_str::<serde_json::Value>(raw)
                    .ok()
                    .and_then(|v| v.get("id").and_then(|id| id.as_str()).map(ToOwned::to_owned))
                    .unwrap_or_else(|| "unknown".to_owned());
                WebRtcResponse::error(fallback_id, 400, format!("INVALID_REQUEST_JSON: {err}"))
            }
        };
        let json = serde_json::to_string(&response).unwrap_or_else(|err| {
            serde_json::to_string(&WebRtcResponse::error(&response.id, 500, format!("RESPONSE_SERIALIZE_ERROR: {err}")))
                .unwrap_or_default()
        });
        frame_response_json(&response.id, &json)
    }

    fn extract_request_body(&self, req: &WebRtcRequest) -> Result<(Option<Vec<u8>>, bool), Box<WebRtcResponse>> {
        if let Some(json_val) = &req.body {
            let encoded = serde_json::to_vec(json_val)
                .map_err(|err| Box::new(WebRtcResponse::error(&req.id, 400, format!("INVALID_JSON_BODY: {err}"))))?;
            if encoded.len() > self.max_body_bytes {
                return Err(Box::new(WebRtcResponse::error(&req.id, 413, "PAYLOAD_TOO_LARGE")));
            }
            return Ok((Some(encoded), true));
        }
        if let Some(raw) = &req.raw_body {
            if req.is_base64.unwrap_or(false) {
                let max_encoded_len = self.max_body_bytes.saturating_mul(4) / 3 + 4;
                if (self.max_body_bytes == 0 && !raw.is_empty()) || raw.len() > max_encoded_len {
                    return Err(Box::new(WebRtcResponse::error(&req.id, 413, "PAYLOAD_TOO_LARGE")));
                }
                let decoded = data_encoding::BASE64
                    .decode(raw.as_bytes())
                    .map_err(|_| Box::new(WebRtcResponse::error(&req.id, 400, "INVALID_BASE64_BODY")))?;
                if decoded.len() > self.max_body_bytes {
                    return Err(Box::new(WebRtcResponse::error(&req.id, 413, "PAYLOAD_TOO_LARGE")));
                }
                return Ok((Some(decoded), false));
            }
            if raw.len() > self.max_body_bytes {
                return Err(Box::new(WebRtcResponse::error(&req.id, 413, "PAYLOAD_TOO_LARGE")));
            }
            return Ok((Some(raw.as_bytes().to_vec()), false));
        }
        Ok((None, false))
    }
}

fn parse_allowed_method(raw: &str) -> Option<reqwest::Method> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "GET" => Some(reqwest::Method::GET),
        "POST" => Some(reqwest::Method::POST),
        "PUT" => Some(reqwest::Method::PUT),
        "DELETE" => Some(reqwest::Method::DELETE),
        "PATCH" => Some(reqwest::Method::PATCH),
        "HEAD" => Some(reqwest::Method::HEAD),
        "OPTIONS" => Some(reqwest::Method::OPTIONS),
        _ => None,
    }
}

fn build_sanitized_headers(
    client_headers: &HashMap<String, String>,
    client_id: Uuid,
    is_json_body: bool,
) -> Result<HeaderMap, String> {
    let configured_ip_header = CONFIG.ip_header();
    let configured_ip_trimmed = configured_ip_header.trim();
    let mut has_content_type = false;
    let mut map = HeaderMap::new();

    for (raw_name, raw_val) in client_headers {
        let lower = raw_name.trim().to_ascii_lowercase();
        if STRIPPED_REQUEST_HEADERS.contains(&lower.as_str())
            || (!configured_ip_trimmed.is_empty() && lower == configured_ip_trimmed.to_ascii_lowercase())
        {
            continue;
        }
        if lower == "content-type" {
            has_content_type = true;
        }
        let name = HeaderName::from_bytes(raw_name.trim().as_bytes())
            .map_err(|_| format!("INVALID_HEADER_NAME: {raw_name}"))?;
        let val = HeaderValue::from_str(raw_val).map_err(|_| format!("INVALID_HEADER_VALUE: {raw_name}"))?;
        map.insert(name, val);
    }

    if is_json_body && !has_content_type {
        map.insert(HeaderName::from_static("content-type"), HeaderValue::from_static("application/json"));
    }

    let synth_ip = synthetic_client_ip(client_id).to_string();
    let synth_val = HeaderValue::from_str(&synth_ip).map_err(|_| "INVALID_SYNTHETIC_IP".to_owned())?;
    map.insert(HeaderName::from_static("x-webrtc-tunnel"), HeaderValue::from_static("true"));
    map.insert(HeaderName::from_static("x-real-ip"), synth_val.clone());

    if CONFIG._ip_header_enabled()
        && !configured_ip_trimmed.is_empty()
        && !configured_ip_trimmed.eq_ignore_ascii_case("x-real-ip")
        && let Ok(extra_name) = HeaderName::from_bytes(configured_ip_trimmed.as_bytes())
    {
        map.insert(extra_name, synth_val);
    }
    Ok(map)
}

fn is_binary_content_type(content_type: &str) -> bool {
    let media_type = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    media_type.starts_with("image/")
        || media_type.starts_with("video/")
        || media_type.starts_with("audio/")
        || matches!(media_type.as_str(), "application/octet-stream" | "application/pdf" | "application/zip")
}

async fn build_proxy_response(req_id: &str, upstream: reqwest::Response) -> WebRtcResponse {
    let status = upstream.status().as_u16();
    let mut headers = HashMap::new();
    for (name, value) in upstream.headers() {
        if let Ok(val_str) = value.to_str() {
            headers
                .entry(name.as_str().to_ascii_lowercase())
                .and_modify(|existing: &mut String| {
                    existing.push_str(", ");
                    existing.push_str(val_str);
                })
                .or_insert_with(|| val_str.to_owned());
        }
    }
    let bytes = match upstream.bytes().await {
        Ok(b) => b,
        Err(err) => return WebRtcResponse::error(req_id, 500, format!("UPSTREAM_BODY_READ_ERROR: {err}")),
    };
    let content_type = headers.get("content-type").map_or("", String::as_str);
    if is_binary_content_type(content_type) {
        return WebRtcResponse::binary(req_id, status, headers, data_encoding::BASE64.encode(&bytes));
    }
    if bytes.is_empty() {
        return WebRtcResponse { id: req_id.to_owned(), status, headers, body: None, base64_data: None, error: None };
    }
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return WebRtcResponse::binary(req_id, status, headers, data_encoding::BASE64.encode(&bytes));
    };
    if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(text) {
        let error = (status >= 400)
            .then(|| json_val.get("error").and_then(|v| v.as_str()).map(ToOwned::to_owned))
            .flatten();
        WebRtcResponse { id: req_id.to_owned(), status, headers, body: Some(json_val), base64_data: None, error }
    } else {
        let text_owned = text.to_owned();
        let error = (status >= 400).then(|| text_owned.clone());
        WebRtcResponse {
            id: req_id.to_owned(),
            status,
            headers,
            body: Some(serde_json::Value::String(text_owned)),
            base64_data: None,
            error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;
    use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener};

    #[derive(Clone)]
    struct CapturedRequest { request_line: String, headers: HashMap<String, String>, body: Vec<u8> }

    struct MockReply { status: u16, content_type: &'static str, extra_headers: Vec<(&'static str, &'static str)>, body: Vec<u8> }

    impl MockReply {
        fn new(status: u16, content_type: &'static str, body: &[u8]) -> Self {
            Self { status, content_type, extra_headers: vec![], body: body.to_vec() }
        }
    }

    async fn spawn_mock_server<F>(handler: F) -> (u16, tokio::sync::mpsc::UnboundedReceiver<CapturedRequest>)
    where
        F: Fn(&CapturedRequest) -> MockReply + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let handler = Arc::new(handler);
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let (tx, handler) = (tx.clone(), Arc::clone(&handler));
                tokio::spawn(async move {
                    let (mut buf, mut tmp) = (Vec::new(), [0u8; 4096]);
                    let header_end = loop {
                        let Ok(n) = socket.read(&mut tmp).await else { return };
                        if n == 0 { return; }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break pos; }
                    };
                    let header_text = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                    let mut lines = header_text.split("\r\n");
                    let request_line = lines.next().unwrap_or_default().to_owned();
                    let headers: HashMap<String, String> = lines
                        .filter_map(|l| l.split_once(':'))
                        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
                        .collect();
                    let content_len = headers.get("content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                    let mut body = buf[header_end + 4..].to_vec();
                    while body.len() < content_len {
                        let Ok(n) = socket.read(&mut tmp).await else { return };
                        if n == 0 { break; }
                        body.extend_from_slice(&tmp[..n]);
                    }
                    body.truncate(content_len);
                    let captured = CapturedRequest { request_line, headers, body };
                    drop(tx.send(captured.clone()));
                    let reply = handler(&captured);
                    let mut head = format!(
                        "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                        reply.status, reply.content_type, reply.body.len()
                    );
                    for (k, v) in reply.extra_headers { write!(head, "{k}: {v}\r\n").unwrap(); }
                    head.push_str("\r\n");
                    drop(socket.write_all(head.as_bytes()).await);
                    drop(socket.write_all(&reply.body).await);
                    drop(socket.shutdown().await);
                });
            }
        });
        (port, rx)
    }

    fn make_req(id: &str, method: &str, path: &str) -> WebRtcRequest {
        WebRtcRequest {
            id: id.to_owned(), method: method.to_owned(), path: path.to_owned(),
            headers: HashMap::new(), body: None, raw_body: None, is_base64: None,
        }
    }

    #[tokio::test]
    async fn proxy_dispatches_json_text_and_binary_responses() {
        let (port, mut rx) = spawn_mock_server(|req| {
            if req.request_line.starts_with("GET /sub/api/config") {
                let mut r = MockReply::new(200, "application/json", br#"{"version":"1.37.5"}"#);
                r.extra_headers = vec![("X-Custom-Out", "val")];
                r
            } else if req.request_line.starts_with("GET /sub/alive") {
                MockReply::new(200, "text/plain", b"alive-ok")
            } else if req.request_line.starts_with("GET /sub/icons/x.png") {
                MockReply::new(200, "image/png", &[0x89, 0x50, 0x4e, 0x47])
            } else if req.request_line.starts_with("GET /sub/icons/raw.ico") {
                MockReply::new(200, "application/x-icon", &[0x00, 0xff, 0xfe, 0x01])
            } else if req.request_line.starts_with("POST /sub/attachments/1") {
                MockReply::new(200, "application/octet-stream", &req.body)
            } else if req.request_line.starts_with("POST /sub/identity/") {
                MockReply::new(400, "application/json", br#"{"error":"invalid_grant"}"#)
            } else {
                MockReply::new(500, "text/plain", b"upstream-oops")
            }
        }).await;

        let proxy = TunnelProxy::for_rocket_port(port, "/sub/");
        let cid = Uuid::new_v4();

        let r_json = proxy.dispatch_request(make_req("1", "GET", "/api/config?foo=bar"), cid).await;
        assert_eq!((r_json.status, r_json.body, r_json.error), (200, Some(serde_json::json!({"version": "1.37.5"})), None));
        assert_eq!(r_json.headers.get("x-custom-out").map(String::as_str), Some("val"));

        let r_txt = proxy.dispatch_request(make_req("2", "GET", "/alive"), cid).await;
        assert_eq!((r_txt.status, r_txt.body), (200, Some(serde_json::Value::String("alive-ok".to_owned()))));

        let r_img = proxy.dispatch_request(make_req("3", "GET", "/icons/x.png"), cid).await;
        assert_eq!((r_img.status, r_img.body, r_img.base64_data), (200, None, Some(data_encoding::BASE64.encode(&[0x89, 0x50, 0x4e, 0x47]))));

        let r_ico = proxy.dispatch_request(make_req("3b", "GET", "/icons/raw.ico"), cid).await;
        assert_eq!((r_ico.status, r_ico.body, r_ico.base64_data), (200, None, Some(data_encoding::BASE64.encode(&[0x00, 0xff, 0xfe, 0x01]))));

        let mut up_req = make_req("4", "POST", "/attachments/1");
        up_req.raw_body = Some(data_encoding::BASE64.encode(b"\x01\x02\x03"));
        up_req.is_base64 = Some(true);
        let r_up = proxy.dispatch_request(up_req, cid).await;
        assert_eq!((r_up.status, r_up.base64_data), (200, Some(data_encoding::BASE64.encode(b"\x01\x02\x03"))));

        let r_err = proxy.dispatch_request(make_req("5", "POST", "/identity/connect/token"), cid).await;
        assert_eq!((r_err.status, r_err.error.as_deref()), (400, Some("invalid_grant")));

        let r_txt_err = proxy.dispatch_request(make_req("6", "GET", "/api/boom"), cid).await;
        assert_eq!((r_txt_err.status, r_txt_err.error.as_deref()), (500, Some("upstream-oops")));

        assert_eq!(rx.recv().await.unwrap().request_line, "GET /sub/api/config?foo=bar HTTP/1.1");
        assert_eq!(TunnelProxy::for_rocket_port(1, "/").dispatch_request(make_req("7", "GET", "/alive"), cid).await.status, 502);
    }

    #[tokio::test]
    async fn proxy_rejects_unsupported_method_and_invalid_payloads() {
        let proxy = TunnelProxy::new("http://127.0.0.1:9");
        let cid = Uuid::new_v4();
        for method in ["TRACE", "CONNECT", "PROPFIND"] {
            assert_eq!(proxy.dispatch_request(make_req("m1", method, "/alive"), cid).await.status, 405);
        }
        let mut bad_b64 = make_req("b1", "POST", "/api/ciphers");
        bad_b64.raw_body = Some("!!!not-base64!!!".to_owned());
        bad_b64.is_base64 = Some(true);
        assert_eq!(proxy.dispatch_request(bad_b64, cid).await.status, 400);

        let frames_unknown = proxy.handle_raw_message_frames(r#"{"method":123"#, cid).await;
        let resp_unknown: WebRtcResponse = serde_json::from_str(&frames_unknown[0]).unwrap();
        assert_eq!((resp_unknown.status, resp_unknown.id.as_str()), (400, "unknown"));

        let frames_with_id = proxy.handle_raw_message_frames(r#"{"id":"bad-1","method":123}"#, cid).await;
        let resp_with_id: WebRtcResponse = serde_json::from_str(&frames_with_id[0]).unwrap();
        assert_eq!((resp_with_id.status, resp_with_id.id.as_str()), (400, "bad-1"));
    }

    #[tokio::test]
    async fn proxy_enforces_path_allowlist_forbids_admin_and_traversal() {
        let proxy = TunnelProxy::new("http://127.0.0.1:9");
        let cid = Uuid::new_v4();
        for allowed in ["/alive", "/app-id.json", "/api/config?x=1", "/identity/connect/token", "/icons/a/b.png", "/attachments/1/2"] {
            assert_eq!(classify_path(allowed), PathDecision::Allow(allowed.to_owned()));
        }
        for notif in ["/notifications", "/notifications/hub", "/notifications/hub?access_token=t"] {
            assert_eq!(classify_path(notif), PathDecision::NotificationsUnsupported);
            let resp = proxy.dispatch_request(make_req("n", "GET", notif), cid).await;
            assert_eq!((resp.status, resp.error.as_deref()), (404, Some("TUNNEL_NOTIFICATIONS_UNSUPPORTED")));
        }
        for forbidden in [
            "/admin", "/admin/users", "/", "/events/123", "/api/../admin", "/api/%2e%2e/admin",
            "/api%2f..%2fadmin", "//evil.com/api/config", "/api/\\admin", "/api/foo\0bar",
            "/api/foo\r\nbar", "/api/%ff", "relative/api/config", "",
        ] {
            assert_eq!(classify_path(forbidden), PathDecision::Forbidden);
            let resp = proxy.dispatch_request(make_req("f", "GET", forbidden), cid).await;
            assert_eq!((resp.status, resp.error.as_deref()), (403, Some("TUNNEL_PATH_FORBIDDEN")));
        }
    }

    #[tokio::test]
    async fn proxy_strips_spoofed_headers_and_injects_synthetic_client_ip() {
        let (port, mut rx) = spawn_mock_server(|_| MockReply::new(200, "application/json", b"{}")).await;
        let proxy = TunnelProxy::for_rocket_port(port, "");
        let cid = Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();
        let expected_ip = synthetic_client_ip(cid);
        assert_eq!(expected_ip, synthetic_client_ip(cid));
        assert_ne!(expected_ip, synthetic_client_ip(Uuid::new_v4()));
        assert!(matches!(expected_ip, IpAddr::V6(v6) if v6.octets()[..4] == [0xfd, 0x4e, 0x6d, 0x64]));

        let mut req = make_req("h1", "POST", "/api/ciphers");
        req.body = Some(serde_json::json!({"name": "vault"}));
        req.raw_body = Some("ignored-raw".to_owned());
        req.headers = [
            ("Host", "evil.example"), ("Connection", "keep-alive"), ("Content-Length", "9999"),
            ("X-Real-IP", "1.2.3.4"), ("X-Forwarded-For", "5.6.7.8"), ("X-Forwarded-Proto", "http"),
            ("X-Forwarded-Host", "spoof.local"), ("Forwarded", "for=9.9.9.9"), ("Authorization", "Bearer tok-123"),
        ].into_iter().map(|(k, v)| (k.to_owned(), v.to_owned())).collect();

        assert_eq!(proxy.dispatch_request(req, cid).await.status, 200);
        let cap = rx.recv().await.unwrap();
        assert_eq!(cap.headers.get("host").map(String::as_str), Some(format!("127.0.0.1:{port}").as_str()));
        assert_eq!(cap.headers.get("x-webrtc-tunnel").map(String::as_str), Some("true"));
        assert_eq!(cap.headers.get("x-real-ip").map(String::as_str), Some(expected_ip.to_string().as_str()));
        assert_eq!(cap.headers.get("authorization").map(String::as_str), Some("Bearer tok-123"));
        assert_eq!(cap.headers.get("content-type").map(String::as_str), Some("application/json"));
        assert_eq!(cap.body, br#"{"name":"vault"}"#);
        for stripped in ["x-forwarded-for", "x-forwarded-proto", "x-forwarded-host", "forwarded"] {
            assert!(!cap.headers.contains_key(stripped), "header {stripped} must be stripped");
        }
    }

    #[tokio::test]
    async fn proxy_enforces_max_body_bytes_and_8_in_flight_cap() {
        assert_eq!(configured_max_body_bytes(None, None), DEFAULT_MAX_BODY_BYTES);
        assert_eq!(configured_max_body_bytes(Some(100), None), DEFAULT_MAX_BODY_BYTES);
        assert_eq!(configured_max_body_bytes(Some(100), Some(200)), 200 * 1024);
        assert_eq!(configured_max_body_bytes(Some(1_000_000), Some(100)), DEFAULT_MAX_BODY_BYTES);

        let proxy = TunnelProxy::new("http://127.0.0.1:9").with_max_body_bytes(64);
        let cid = Uuid::new_v4();

        let mut big_json = make_req("p1", "POST", "/api/ciphers");
        big_json.body = Some(serde_json::json!({"data": "x".repeat(100)}));
        let r1 = proxy.dispatch_request(big_json, cid).await;
        assert_eq!((r1.status, r1.error.as_deref()), (413, Some("PAYLOAD_TOO_LARGE")));

        let mut big_txt = make_req("p2", "POST", "/api/ciphers");
        big_txt.raw_body = Some("a".repeat(65));
        assert_eq!(proxy.dispatch_request(big_txt, cid).await.status, 413);

        let mut big_b64 = make_req("p3", "POST", "/attachments/1");
        big_b64.raw_body = Some("A".repeat(200));
        big_b64.is_base64 = Some(true);
        assert_eq!(proxy.dispatch_request(big_b64, cid).await.status, 413);

        let sem = TunnelProxy::max_in_flight_semaphore();
        assert_eq!(sem.available_permits(), MAX_IN_FLIGHT_PER_CHANNEL);
        let mut permits = Vec::new();
        for _ in 0..8 { permits.push(sem.try_acquire().unwrap()); }
        assert!(sem.try_acquire().is_err());
        drop(permits);
        assert_eq!(sem.available_permits(), 8);
    }
}
