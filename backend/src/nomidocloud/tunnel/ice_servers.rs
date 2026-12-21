//! Hub ICE (STUN/TURN) server configuration provider for the WebRTC tunnel.
//!
//! Fetches ephemeral TURN credentials and STUN endpoints from the hub's
//! `GET /api/signaling/ice-servers` endpoint (`hub-contract.md` K-1), caches
//! them until `REFRESH_MARGIN_SECONDS` before expiry, and falls back to the
//! hub's own STUN port when the hub is unreachable or returns invalid data.

use std::{fmt, time::Duration};

use serde::Deserialize;
use tokio::sync::Mutex;
use webrtc::peer_connection::RTCIceServer;

pub const ICE_SERVERS_PATH: &str = "/api/signaling/ice-servers";
pub const REFRESH_MARGIN_SECONDS: i64 = 600;
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
pub const MIN_TTL_SECONDS: u64 = 300;
pub const MAX_TTL_SECONDS: u64 = 86_400;
pub const FALLBACK_STUN_PORT: u16 = 3478;
pub const MAX_RESPONSE_BYTES: usize = 64 * 1024;

#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct IceServerConfig {
    pub urls: Vec<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub credential: Option<String>,
}

impl fmt::Debug for IceServerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IceServerConfig")
            .field("urls", &self.urls)
            .field("username", &self.username.as_ref().map(|_| "<redacted>"))
            .field("credential", &self.credential.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

impl IceServerConfig {
    #[must_use]
    pub fn to_rtc(&self) -> RTCIceServer {
        RTCIceServer {
            urls: self.urls.clone(),
            username: self.username.as_deref().unwrap_or_default().to_owned(),
            credential: self.credential.as_deref().unwrap_or_default().to_owned(),
        }
    }
}

#[derive(Deserialize)]
pub struct IceServersResponse {
    pub ice_servers: Vec<IceServerConfig>,
    pub ttl_seconds: u64,
}

struct CachedIceServers {
    servers: Vec<IceServerConfig>,
    expires_at_unix: i64,
}

pub struct HubIceServerProvider {
    http: reqwest::Client,
    endpoint: String,
    api_key: String,
    hub_host: String,
    cache: Mutex<Option<CachedIceServers>>,
}

impl fmt::Debug for HubIceServerProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HubIceServerProvider")
            .field("endpoint", &self.endpoint)
            .field("hub_host", &self.hub_host)
            .finish_non_exhaustive()
    }
}

/// Parses and validates `hub_url`, returning `(base_url, hub_host)`.
pub fn hub_http_base_and_host(hub_url: &str) -> Result<(String, String), String> {
    let parsed = url::Url::parse(hub_url.trim()).map_err(|_| "invalid hub_url".to_owned())?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("hub_url must not contain credentials".to_owned());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("hub_url must not contain query or fragment".to_owned());
    }
    let Some(host) = parsed.host() else {
        return Err("hub_url must contain a host".to_owned());
    };
    let Some(host_str) = parsed.host_str() else {
        return Err("hub_url must contain a host".to_owned());
    };
    let is_loopback = match host {
        url::Host::Domain(domain) => domain.eq_ignore_ascii_case("localhost"),
        url::Host::Ipv4(ip) => ip.is_loopback(),
        url::Host::Ipv6(ip) => ip.is_loopback(),
    };
    match parsed.scheme() {
        "https" => {}
        "http" if is_loopback => {}
        "http" => return Err("hub_url must use https for non-loopback hosts".to_owned()),
        _ => return Err("hub_url must use https scheme".to_owned()),
    }
    let scheme = parsed.scheme();
    let path = parsed.path().trim_end_matches('/');
    let base = match parsed.port() {
        Some(port) => format!("{scheme}://{host_str}:{port}{path}"),
        None => format!("{scheme}://{host_str}{path}"),
    };
    Ok((base, host_str.to_owned()))
}

#[must_use]
pub fn fallback_ice_servers(hub_host: &str) -> Vec<IceServerConfig> {
    vec![IceServerConfig {
        urls: vec![format!("stun:{hub_host}:{FALLBACK_STUN_PORT}")],
        username: None,
        credential: None,
    }]
}

/// Validates a parsed hub ICE servers payload against contract K-1 bounds.
pub fn validate_response(resp: IceServersResponse) -> Result<(Vec<IceServerConfig>, u64), String> {
    if resp.ice_servers.is_empty() {
        return Err("ice_servers list is empty".to_owned());
    }
    if !(MIN_TTL_SECONDS..=MAX_TTL_SECONDS).contains(&resp.ttl_seconds) {
        return Err("ttl_seconds out of allowed range".to_owned());
    }

    for server in &resp.ice_servers {
        if server.urls.is_empty() {
            return Err("ice_server urls list is empty".to_owned());
        }
        let mut requires_auth = false;
        for url in &server.urls {
            if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err("ice_server url contains invalid characters".to_owned());
            }
            let remainder = if let Some(rest) = url.strip_prefix("stun:") {
                rest
            } else if let Some(rest) = url.strip_prefix("turn:") {
                requires_auth = true;
                rest
            } else if let Some(rest) = url.strip_prefix("turns:") {
                requires_auth = true;
                rest
            } else {
                return Err("ice_server url has unsupported scheme".to_owned());
            };
            if remainder.is_empty() {
                return Err("ice_server url is missing target".to_owned());
            }
        }
        if requires_auth {
            let has_user = server.username.as_deref().is_some_and(|u| !u.trim().is_empty());
            let has_cred = server.credential.as_deref().is_some_and(|c| !c.trim().is_empty());
            if !has_user || !has_cred {
                return Err("turn/turns server missing username or credential".to_owned());
            }
        }
    }

    Ok((resp.ice_servers, resp.ttl_seconds))
}

fn is_nas_supported_ice_url(url: &str) -> bool {
    if url.starts_with("stun:") {
        return true;
    }
    let Some(rest) = url.strip_prefix("turn:") else {
        return false;
    };
    let Some((_, query)) = rest.split_once('?') else {
        return true;
    };
    query.split('&').all(|pair| {
        !matches!(
            pair.split_once('='),
            Some((key, value)) if key.eq_ignore_ascii_case("transport") && !value.eq_ignore_ascii_case("udp")
        )
    })
}

/// Retains STUN URLs and UDP TURN URLs supported by `webrtc`'s NAS ICE gatherer.
#[must_use]
pub fn filter_for_nas(servers: Vec<IceServerConfig>) -> Vec<IceServerConfig> {
    servers
        .into_iter()
        .filter_map(|mut server| {
            server.urls.retain(|url| is_nas_supported_ice_url(url));
            (!server.urls.is_empty()).then_some(server)
        })
        .collect()
}

impl HubIceServerProvider {
    pub fn new(hub_url: &str, api_key: String) -> Result<Self, String> {
        Self::with_timeout(hub_url, api_key, FETCH_TIMEOUT)
    }

    #[allow(clippy::needless_pass_by_value)]
    pub(crate) fn with_timeout(hub_url: &str, api_key: String, timeout: Duration) -> Result<Self, String> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Err("hub_api_key must not be empty".to_owned());
        }
        let (base, hub_host) = hub_http_base_and_host(hub_url)?;

        if rustls::crypto::CryptoProvider::get_default().is_none() {
            drop(rustls::crypto::ring::default_provider().install_default());
        }

        let http = reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| format!("failed to build HTTP client: {err}"))?;

        Ok(Self {
            http,
            endpoint: format!("{base}{ICE_SERVERS_PATH}"),
            api_key: trimmed_key.to_owned(),
            hub_host,
            cache: Mutex::new(None),
        })
    }

    pub async fn ice_servers(&self) -> Vec<IceServerConfig> {
        self.ice_servers_at(chrono::Utc::now().timestamp()).await
    }

    pub async fn ice_servers_at(&self, now_unix: i64) -> Vec<IceServerConfig> {
        let mut cache = self.cache.lock().await;
        if let Some(cached) = cache.as_ref()
            && cached.expires_at_unix.saturating_sub(now_unix) >= REFRESH_MARGIN_SECONDS
        {
            return cached.servers.clone();
        }

        let fetch_res = match self.fetch().await {
            Ok((servers, ttl)) => {
                let filtered = filter_for_nas(servers);
                if filtered.is_empty() {
                    Err("no UDP-compatible ICE servers in response".to_owned())
                } else {
                    Ok((filtered, ttl))
                }
            }
            Err(err) => Err(err),
        };

        match fetch_res {
            Ok((servers, ttl)) => {
                info!("Hub ICE servers refreshed: {} entries, ttl {}s", servers.len(), ttl);
                let expires_at_unix = now_unix.saturating_add(i64::try_from(ttl).unwrap_or(i64::MAX));
                *cache = Some(CachedIceServers {
                    servers: servers.clone(),
                    expires_at_unix,
                });
                servers
            }
            Err(reason) => {
                *cache = None;
                warn!("Hub ICE servers unavailable ({reason}); using hub STUN fallback");
                fallback_ice_servers(&self.hub_host)
            }
        }
    }

    async fn fetch(&self) -> Result<(Vec<IceServerConfig>, u64), String> {
        let mut response = self
            .http
            .get(&self.endpoint)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .map_err(|err| {
                if err.is_timeout() {
                    "request timed out".to_owned()
                } else if err.is_connect() {
                    "connection failed".to_owned()
                } else {
                    "request failed".to_owned()
                }
            })?;

        let status = response.status();
        if !status.is_success() {
            return Err(format!("hub returned status {}", status.as_u16()));
        }

        let max_bytes_u64 = u64::try_from(MAX_RESPONSE_BYTES).unwrap_or(u64::MAX);
        if response.content_length().is_some_and(|len| len > max_bytes_u64) {
            return Err("response body exceeded size limit".to_owned());
        }

        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "failed to read response body".to_owned())?
        {
            if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                return Err("response body exceeded size limit".to_owned());
            }
            body.extend_from_slice(&chunk);
        }

        let parsed: IceServersResponse =
            serde_json::from_slice(&body).map_err(|_| "malformed response body".to_owned())?;
        validate_response(parsed)
    }
}
