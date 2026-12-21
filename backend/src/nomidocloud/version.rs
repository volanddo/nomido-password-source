//! C-1 Version payload served on `GET /api/version`.
//!
//! Returns `{"version", "web_build_id", "min_mobile_version", "api_level"}`
//! as `application/json` with `Cache-Control: no-store`.

use std::sync::LazyLock;

use regex::Regex;
use rocket::{
    http::Header,
    serde::json::{Json, Value},
};

use crate::CONFIG;

/// Fallback returned when the build version cannot be parsed.
const FALLBACK_VERSION: &str = "1.0.0";

static SEMVER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{1,6})\.(\d{1,6})\.(\d{1,6})").expect("valid semver regex"));

/// Extracts the first `MAJOR.MINOR.PATCH` triple from `raw`.
/// Falls back to `1.0.0` when `raw` is absent or contains no such triple.
pub fn normalized_version(raw: Option<&str>) -> String {
    raw.and_then(|value| SEMVER_RE.find(value))
        .map_or_else(|| FALLBACK_VERSION.to_owned(), |m| m.as_str().to_owned())
}

/// Builds the C-1 JSON body from the build version and the configuration.
pub fn build_version_payload() -> Value {
    json!({
        "version": normalized_version(crate::VERSION),
        "web_build_id": CONFIG.web_build_id(),
        "min_mobile_version": CONFIG.min_mobile_version(),
        "api_level": CONFIG.api_level(),
    })
}

/// JSON response carrying `Cache-Control: no-store`.
#[derive(rocket::Responder)]
pub struct VersionResponse(Json<Value>, Header<'static>);

/// Produces the `GET /api/version` response (200, JSON, no-store).
pub fn version_response() -> VersionResponse {
    VersionResponse(
        Json(build_version_payload()),
        Header::new("Cache-Control", "no-store"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_version_extracts_semver_triple() {
        assert_eq!(normalized_version(Some("2026.6.0")), "2026.6.0");
        assert_eq!(normalized_version(Some("v1.37.5-rc1")), "1.37.5");
        assert_eq!(normalized_version(Some("build 10.0.123 x")), "10.0.123");
    }

    #[test]
    fn normalized_version_falls_back_when_unparseable() {
        assert_eq!(normalized_version(None), "1.0.0");
        assert_eq!(normalized_version(Some("")), "1.0.0");
        assert_eq!(normalized_version(Some("dev")), "1.0.0");
        assert_eq!(normalized_version(Some("1.2")), "1.0.0");
    }

    #[test]
    fn version_payload_has_exact_c1_keys() {
        let payload = build_version_payload();
        let object = payload.as_object().expect("payload is a JSON object");
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec!["api_level", "min_mobile_version", "version", "web_build_id"]);
        assert!(payload["version"].is_string());
        assert!(payload["web_build_id"].is_string());
        assert!(payload["min_mobile_version"].is_string());
        assert!(payload["api_level"].is_u64());
    }
}
