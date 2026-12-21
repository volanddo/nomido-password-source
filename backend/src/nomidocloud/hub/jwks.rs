//! Multi-URL OIDC JWKS cache: keys are cached by `(jwks_url, kid)` for one hour
//! and refetched at most once per minute when a token names an unknown `kid`.

use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, LazyLock, RwLock},
    time::{Duration, Instant},
};

use jsonwebtoken::DecodingKey;
use reqwest::header;
use serde::Deserialize;

const CACHE_TTL: Duration = Duration::from_secs(3600);
const UNKNOWN_KID_REFETCH_INTERVAL: Duration = Duration::from_secs(60);
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JwksError {
    InvalidUrl(String),
    FetchFailed(String),
    InvalidDocument(String),
    KeyNotFound,
    Throttled,
}

impl fmt::Display for JwksError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JwksError::InvalidUrl(msg) => write!(f, "Invalid JWKS URL: {msg}"),
            JwksError::FetchFailed(msg) => write!(f, "JWKS fetch failed: {msg}"),
            JwksError::InvalidDocument(msg) => write!(f, "Invalid JWKS document: {msg}"),
            JwksError::KeyNotFound => write!(f, "JWKS key not found"),
            JwksError::Throttled => write!(f, "JWKS refetch throttled"),
        }
    }
}

impl std::error::Error for JwksError {}

#[derive(Default)]
struct UrlCacheEntry {
    keys: HashMap<String, DecodingKey>,
    fetched_at: Option<Instant>,
    last_attempt: Option<Instant>,
}

pub struct JwksCache {
    entries: RwLock<HashMap<String, UrlCacheEntry>>,
    fetch_locks: RwLock<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl JwksCache {
    pub fn new() -> Self {
        JwksCache {
            entries: RwLock::new(HashMap::new()),
            fetch_locks: RwLock::new(HashMap::new()),
        }
    }

    fn lookup(&self, jwks_url: &str, kid: &str) -> (Option<DecodingKey>, Option<Instant>, Option<Instant>) {
        let Ok(entries) = self.entries.read() else {
            return (None, None, None);
        };
        match entries.get(jwks_url) {
            Some(entry) => (entry.keys.get(kid).cloned(), entry.fetched_at, entry.last_attempt),
            None => (None, None, None),
        }
    }

    fn fetch_lock_for(&self, jwks_url: &str) -> Arc<tokio::sync::Mutex<()>> {
        if let Ok(locks) = self.fetch_locks.read()
            && let Some(lock) = locks.get(jwks_url)
        {
            return Arc::clone(lock);
        }
        let mut locks = self.fetch_locks.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(locks.entry(jwks_url.to_owned()).or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))))
    }

    fn mark_attempt(&self, jwks_url: &str, now: Instant) {
        if let Ok(mut entries) = self.entries.write() {
            entries.entry(jwks_url.to_owned()).or_default().last_attempt = Some(now);
        }
    }

    fn store(&self, jwks_url: &str, keys: HashMap<String, DecodingKey>, now: Instant) {
        if let Ok(mut entries) = self.entries.write() {
            let entry = entries.entry(jwks_url.to_owned()).or_default();
            entry.keys = keys;
            entry.fetched_at = Some(now);
        }
    }
}

impl Default for JwksCache {
    fn default() -> Self {
        Self::new()
    }
}

pub static JWKS: LazyLock<JwksCache> = LazyLock::new(JwksCache::new);

static JWKS_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    drop(rustls::crypto::ring::default_provider().install_default());
    let mut headers = header::HeaderMap::new();
    headers.insert(header::USER_AGENT, header::HeaderValue::from_static("NomidocloudPassword"));
    reqwest::Client::builder()
        .default_headers(headers)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(FETCH_TIMEOUT)
        .build()
        .expect("Failed to build JWKS HTTP client")
});

#[derive(Deserialize)]
struct JwksDocument {
    keys: Vec<Jwk>,
}

#[derive(Deserialize)]
struct Jwk {
    kty: String,
    kid: Option<String>,
    alg: Option<String>,
    #[serde(rename = "use")]
    use_: Option<String>,
    n: Option<String>,
    e: Option<String>,
}

/// Parses a JWKS document, keeping only `RSA` / `RS256` / `sig` keys that carry a `kid`.
pub fn parse_jwks(body: &str) -> Result<HashMap<String, DecodingKey>, String> {
    let doc: JwksDocument = serde_json::from_str(body).map_err(|_| "Invalid JWKS document".to_owned())?;
    let mut keys = HashMap::new();
    for jwk in doc.keys {
        if jwk.kty != "RSA" || jwk.alg.as_deref() != Some("RS256") || jwk.use_.as_deref() != Some("sig") {
            continue;
        }
        let (Some(kid), Some(n), Some(e)) = (jwk.kid, jwk.n, jwk.e) else {
            continue;
        };
        if let Ok(key) = DecodingKey::from_rsa_components(&n, &e) {
            keys.insert(kid, key);
        }
    }
    if keys.is_empty() {
        return Err("JWKS document contains no usable RS256 signing key".to_owned());
    }
    Ok(keys)
}

/// Decides whether the JWKS must be fetched. Any attempt (successful or not) in the last 60 s
/// blocks a new fetch; otherwise a stale cache (older than 1 h) or an unknown `kid` allows it.
pub fn should_refetch(
    fetched_at: Option<Instant>,
    last_attempt: Option<Instant>,
    now: Instant,
    kid_known: bool,
) -> bool {
    let Some(last) = fetched_at.into_iter().chain(last_attempt).max() else {
        return true;
    };
    if now.saturating_duration_since(last) <= UNKNOWN_KID_REFETCH_INTERVAL {
        return false;
    }
    let stale = fetched_at.is_none_or(|t| now.saturating_duration_since(t) > CACHE_TTL);
    stale || !kid_known
}

/// Validates that a JWKS URL uses `https`, or `http` strictly for the `home` host or loopback.
pub fn validate_jwks_url(raw_url: &str) -> Result<url::Url, JwksError> {
    let trimmed = raw_url.trim();
    let parsed = url::Url::parse(trimmed).map_err(|_| JwksError::InvalidUrl("malformed URL".to_owned()))?;
    if parsed.host().is_none() || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(JwksError::InvalidUrl("missing host or unexpected credentials".to_owned()));
    }
    let allowed = match parsed.scheme() {
        "https" => true,
        "http" => crate::nomidocloud::hub::mode::is_home_or_loopback_http(&parsed),
        _ => false,
    };
    if !allowed {
        return Err(JwksError::InvalidUrl("http is only allowed for home or loopback".to_owned()));
    }
    Ok(parsed)
}

async fn fetch_keys_from_url(jwks_url: &str) -> Result<HashMap<String, DecodingKey>, JwksError> {
    let parsed = validate_jwks_url(jwks_url)?;
    let response = JWKS_CLIENT.get(parsed).send().await.map_err(|_| {
        warn!("JWKS fetch failed: request error");
        JwksError::FetchFailed("request error".to_owned())
    })?;
    let status = response.status();
    if status.is_redirection() {
        warn!("JWKS fetch failed: redirect rejected ({status})");
        return Err(JwksError::FetchFailed("redirect rejected".to_owned()));
    }
    if !status.is_success() {
        warn!("JWKS fetch failed: HTTP status {status}");
        return Err(JwksError::FetchFailed(format!("HTTP {status}")));
    }
    let body = response.text().await.map_err(|_| {
        warn!("JWKS fetch failed: unreadable body");
        JwksError::FetchFailed("unreadable body".to_owned())
    })?;
    parse_jwks(&body).map_err(|e| {
        warn!("JWKS fetch failed: invalid document");
        JwksError::InvalidDocument(e)
    })
}

/// Returns the signing key for `(jwks_url, kid)` using `cache`, refetching when stale or `kid` is unknown.
/// Fetches are serialised per URL and at most one attempt (successful or not) happens per 60 s.
pub async fn key_for_url_with_cache(cache: &JwksCache, jwks_url: &str, kid: &str) -> Result<DecodingKey, JwksError> {
    let normalized = validate_jwks_url(jwks_url)?.to_string();
    let (cached, fetched_at, last_attempt) = cache.lookup(&normalized, kid);
    if let Some(key) = &cached
        && !should_refetch(fetched_at, last_attempt, Instant::now(), true)
    {
        return Ok(key.clone());
    }

    let lock = cache.fetch_lock_for(&normalized);
    let _single_flight = lock.lock().await;
    // Another request may have refreshed the cache while this one waited for the lock.
    let (cached, fetched_at, last_attempt) = cache.lookup(&normalized, kid);
    let now = Instant::now();
    if let Some(key) = &cached
        && !should_refetch(fetched_at, last_attempt, now, true)
    {
        return Ok(key.clone());
    }
    if !should_refetch(fetched_at, last_attempt, now, cached.is_some()) {
        return Err(JwksError::Throttled);
    }

    cache.mark_attempt(&normalized, now);
    let keys = fetch_keys_from_url(&normalized).await?;
    let found = keys.get(kid).cloned();
    cache.store(&normalized, keys, now);
    found.ok_or(JwksError::KeyNotFound)
}

/// Returns the signing key for `(jwks_url, kid)` from the global JWKS cache.
pub async fn key_for_url(jwks_url: &str, kid: &str) -> Result<DecodingKey, JwksError> {
    key_for_url_with_cache(&JWKS, jwks_url, kid).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nomidocloud::hub::token::{
        tests::{FIXTURE_PRIVATE_PEM, FIXTURE_PUBLIC_PEM},
        verify_with_key,
    };
    use jsonwebtoken::{Algorithm, EncodingKey, Header};
    use openssl::rsa::Rsa;
    use serde_json::json;

    fn fixture_jwks(kid: &str) -> String {
        let rsa = Rsa::public_key_from_pem(FIXTURE_PUBLIC_PEM.as_bytes()).unwrap();
        let n = data_encoding::BASE64URL_NOPAD.encode(&rsa.n().to_vec());
        let e = data_encoding::BASE64URL_NOPAD.encode(&rsa.e().to_vec());
        json!({"keys": [
            {"kty": "EC", "kid": "ec1", "alg": "ES256", "use": "sig", "crv": "P-256", "x": "AA", "y": "AA"},
            {"kty": "RSA", "kid": "enc1", "alg": "RS256", "use": "enc", "n": n, "e": e},
            {"kty": "RSA", "kid": kid, "alg": "RS256", "use": "sig", "n": n, "e": e},
        ]})
        .to_string()
    }

    #[test]
    fn parse_jwks_document() {
        let keys = parse_jwks(&fixture_jwks("hub-key-1")).unwrap();
        assert_eq!(keys.len(), 1);
        let key = keys.get("hub-key-1").expect("signing key present");

        // The parsed key verifies a token signed with the fixture private key.
        let now = 1_800_000_000;
        let claims = json!({
            "iss": "nomidocloud-hub", "sub": "s", "email": "a@example.com", "name": "a",
            "aud": "password:nas", "role": "member", "iat": now, "exp": now + 300, "jti": "j",
            "product": "password", "ent_pro": true, "ent_trial_ends_at": null,
        });
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("hub-key-1".to_owned());
        let token = jsonwebtoken::encode(
            &header,
            &claims,
            &EncodingKey::from_rsa_pem(FIXTURE_PRIVATE_PEM.as_bytes()).unwrap(),
        )
        .unwrap();
        assert!(verify_with_key(&token, key, "nas", now).is_ok());

        assert!(parse_jwks("not json").is_err());
        assert!(parse_jwks(r#"{"keys": []}"#).is_err());
    }

    #[test]
    fn refetch_throttle() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        // never fetched
        assert!(should_refetch(None, None, t0, true));
        assert!(should_refetch(None, None, t0, false));
        // known kid, fresh cache
        assert!(!should_refetch(Some(t0), Some(t0), at(30), true));
        assert!(!should_refetch(Some(t0), Some(t0), at(3600), true));
        // known kid, stale cache
        assert!(should_refetch(Some(t0), Some(t0), at(3601), true));
        // unknown kid: at most one refetch per 60 s
        assert!(!should_refetch(Some(t0), Some(t0), at(30), false));
        assert!(!should_refetch(Some(t0), Some(t0), at(60), false));
        assert!(should_refetch(Some(t0), Some(t0), at(61), false));
    }

    #[test]
    fn refetch_throttle_holds_after_failed_attempt() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        // The only fetch ever attempted failed at t0: nothing stored, retries wait 60 s.
        assert!(!should_refetch(None, Some(t0), at(1), false));
        assert!(!should_refetch(None, Some(t0), at(60), true));
        assert!(should_refetch(None, Some(t0), at(61), false));
        // Stale cache whose refresh failed 10 s ago stays throttled.
        assert!(!should_refetch(Some(t0), Some(at(4000)), at(4010), true));
        assert!(should_refetch(Some(t0), Some(at(4000)), at(4061), true));
    }

    #[test]
    fn http_allowlist_for_jwks_urls() {
        assert!(validate_jwks_url("https://hub.nomidocloud.com/.well-known/jwks.json").is_ok());
        assert!(validate_jwks_url("http://home:7780/oidc/jwks.json").is_ok());
        assert!(validate_jwks_url("http://HOME:7780/oidc/jwks.json").is_ok());
        assert!(validate_jwks_url("http://localhost:7780/oidc/jwks.json").is_ok());
        assert!(validate_jwks_url("http://127.0.0.1:7780/oidc/jwks.json").is_ok());
        assert!(validate_jwks_url("http://[::1]:7780/oidc/jwks.json").is_ok());

        assert!(matches!(
            validate_jwks_url("http://hub.nomidocloud.com/.well-known/jwks.json"),
            Err(JwksError::InvalidUrl(_))
        ));
        assert!(matches!(validate_jwks_url("http://10.0.0.1:7780/jwks.json"), Err(JwksError::InvalidUrl(_))));
        assert!(matches!(validate_jwks_url("ftp://home/jwks.json"), Err(JwksError::InvalidUrl(_))));
        assert!(matches!(validate_jwks_url("http://user:pass@home/jwks.json"), Err(JwksError::InvalidUrl(_))));
    }

    async fn serve_once(body: String, status: &str, extra_headers: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n{body}",
            body.len()
        );
        tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                drop(stream.read(&mut buf).await);
                drop(stream.write_all(resp.as_bytes()).await);
            }
        });
        format!("http://{addr}/jwks.json")
    }

    #[tokio::test]
    async fn multi_url_cache_isolates_same_kid_and_rejects_redirects() {
        let rsa2 = Rsa::generate(2048).unwrap();
        let n2 = data_encoding::BASE64URL_NOPAD.encode(&rsa2.n().to_vec());
        let e2 = data_encoding::BASE64URL_NOPAD.encode(&rsa2.e().to_vec());
        let jwks2 = json!({"keys": [{"kty": "RSA", "kid": "shared", "alg": "RS256", "use": "sig", "n": n2, "e": e2}]})
            .to_string();

        let url1 = serve_once(fixture_jwks("shared"), "200 OK", "").await;
        let url2 = serve_once(jwks2, "200 OK", "").await;
        let cache = JwksCache::new();

        let key1 = key_for_url_with_cache(&cache, &url1, "shared").await.unwrap();
        let key2 = key_for_url_with_cache(&cache, &url2, "shared").await.unwrap();

        // Token signed with FIXTURE_PRIVATE_PEM verifies with key1 (url1) and fails BadSignature with key2 (url2).
        let now = 1_800_000_000;
        let claims = json!({
            "iss": "nomido-home:h1", "sub": "s", "email": "a@example.com", "name": "a",
            "aud": "password:h1", "role": "member", "exp": now + 300, "jti": "j",
            "product": "password", "ent_pro": false, "ent_trial_ends_at": null,
        });
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("shared".to_owned());
        let token = jsonwebtoken::encode(
            &header,
            &claims,
            &EncodingKey::from_rsa_pem(FIXTURE_PRIVATE_PEM.as_bytes()).unwrap(),
        )
        .unwrap();
        assert!(
            crate::nomidocloud::hub::token::verify_with_key_for_issuer(&token, &key1, "nomido-home:h1", "h1", now)
                .is_ok()
        );
        assert!(
            crate::nomidocloud::hub::token::verify_with_key_for_issuer(&token, &key2, "nomido-home:h1", "h1", now)
                .is_err()
        );

        let redirect_url = serve_once(String::new(), "302 Found", &format!("Location: {url1}\r\n")).await;
        let err = key_for_url_with_cache(&cache, &redirect_url, "shared").await.unwrap_err();
        assert!(matches!(err, JwksError::FetchFailed(_)));
    }
}
