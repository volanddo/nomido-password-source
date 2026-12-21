//! Hub authentication mode: parsing, settings validation and the guards that
//! close the local or the hub login paths according to the admin-chosen mode.

use serde_json::Value;

use crate::{CONFIG, api::EmptyResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubAuthMode {
    HubOnly,
    HubAndLocal,
    LocalOnly,
}

impl HubAuthMode {
    pub fn allows_hub(self) -> bool {
        !matches!(self, HubAuthMode::LocalOnly)
    }

    pub fn allows_local(self) -> bool {
        !matches!(self, HubAuthMode::HubOnly)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            HubAuthMode::HubOnly => "hub_only",
            HubAuthMode::HubAndLocal => "hub_and_local",
            HubAuthMode::LocalOnly => "local_only",
        }
    }
}

pub fn parse(raw: &str) -> Result<HubAuthMode, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "hub_only" => Ok(HubAuthMode::HubOnly),
        "hub_and_local" => Ok(HubAuthMode::HubAndLocal),
        "local_only" => Ok(HubAuthMode::LocalOnly),
        _ => Err("`HUB_AUTH_MODE` must be one of `hub_only`, `hub_and_local` or `local_only`".to_owned()),
    }
}

/// Computes the effective hub auth mode: Home mode defaults to `hub_only` unless explicitly configured.
pub fn effective_hub_auth_mode_for(home_id: &str, explicit_mode: Option<&str>) -> HubAuthMode {
    if let Some(raw) = explicit_mode {
        return parse(raw).unwrap_or(HubAuthMode::LocalOnly);
    }
    if home_id.trim().is_empty() {
        HubAuthMode::LocalOnly
    } else {
        HubAuthMode::HubOnly
    }
}

/// Current mode from the configuration.
pub fn current() -> HubAuthMode {
    CONFIG.effective_hub_auth_mode()
}

fn is_loopback_http(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

pub(crate) fn is_home_or_loopback_http(url: &url::Url) -> bool {
    is_loopback_http(url)
        || matches!(url.host(), Some(url::Host::Domain(d)) if d.eq_ignore_ascii_case("home"))
}

fn validate_home_url(env_name: &str, raw_url: &str) -> Result<(), String> {
    let Ok(parsed) = url::Url::parse(raw_url.trim()) else {
        return Err(format!("`{env_name}` must be a valid url in Home mode"));
    };
    if parsed.host().is_none() || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(format!("`{env_name}` must be a valid url without credentials"));
    }
    let scheme_ok = match parsed.scheme() {
        "https" => true,
        "http" => is_home_or_loopback_http(&parsed),
        _ => false,
    };
    if !scheme_ok {
        return Err(format!("`{env_name}` must use https (http is only allowed for `home` or loopback)"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn validate_startup_config(
    nomido_home_id: &str,
    home_internal_url: &str,
    home_oidc_jwks_url: &str,
    hub_auth_mode: &str,
    hub_url: &str,
    hub_nas_identifier: &str,
    hub_api_key: &str,
    hub_tunnel_enabled: bool,
    hub_ws_url: &str,
) -> Result<(), String> {
    parse(hub_auth_mode)?;
    if !nomido_home_id.trim().is_empty() {
        validate_home_url("HOME_INTERNAL_URL", home_internal_url)?;
        validate_home_url("HOME_OIDC_JWKS_URL", home_oidc_jwks_url)?;
        if !hub_url.trim().is_empty() {
            let Ok(parsed) = url::Url::parse(hub_url.trim()) else {
                return Err("`HUB_URL` must be a valid url".to_owned());
            };
            let scheme_ok = match parsed.scheme() {
                "https" => true,
                "http" => is_loopback_http(&parsed),
                _ => false,
            };
            if !scheme_ok || parsed.host().is_none() {
                return Err("`HUB_URL` must use https (http is only allowed on loopback)".to_owned());
            }
        }
        return Ok(());
    }

    validate_hub_settings(hub_auth_mode, hub_url, hub_nas_identifier, hub_api_key)?;
    validate_hub_tunnel_settings(hub_auth_mode, hub_tunnel_enabled, hub_ws_url)
}

pub fn validate_hub_settings(mode: &str, url: &str, nas_id: &str, api_key: &str) -> Result<(), String> {
    let mode = parse(mode)?;
    if !mode.allows_hub() {
        return Ok(());
    }

    let Ok(parsed) = url::Url::parse(url.trim()) else {
        return Err("`HUB_URL` must be a valid url when the hub is enabled".to_owned());
    };
    let scheme_ok = match parsed.scheme() {
        "https" => true,
        "http" => is_loopback_http(&parsed),
        _ => false,
    };
    if !scheme_ok || parsed.host().is_none() {
        return Err("`HUB_URL` must use https (http is only allowed on loopback)".to_owned());
    }

    let nas_len = nas_id.chars().count();
    if !(1..=128).contains(&nas_len) {
        return Err("`HUB_NAS_IDENTIFIER` must be between 1 and 128 characters when the hub is enabled".to_owned());
    }

    if api_key.trim().is_empty() {
        return Err("`HUB_API_KEY` must be set when the hub is enabled".to_owned());
    }

    Ok(())
}

pub fn is_tunnel_active(mode: HubAuthMode, tunnel_enabled: bool) -> bool {
    mode.allows_hub() && tunnel_enabled
}

pub fn tunnel_active() -> bool {
    is_tunnel_active(current(), CONFIG.effective_hub_tunnel_enabled())
}

pub fn validate_hub_tunnel_settings(mode: &str, tunnel_enabled: bool, ws_url: &str) -> Result<(), String> {
    let mode = parse(mode)?;
    if !is_tunnel_active(mode, tunnel_enabled) {
        return Ok(());
    }

    let trimmed = ws_url.trim();
    let Ok(parsed) = url::Url::parse(trimmed) else {
        return Err("`HUB_WS_URL` must be a valid url when the hub tunnel is enabled".to_owned());
    };
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err("`HUB_WS_URL` must be a valid url when the hub tunnel is enabled".to_owned());
    }
    let scheme_ok = match parsed.scheme() {
        "wss" => true,
        "ws" => is_loopback_http(&parsed),
        _ => false,
    };
    if !scheme_ok {
        return Err("`HUB_WS_URL` must use wss (ws is only allowed on loopback)".to_owned());
    }
    if trimmed.split_once("://").is_none_or(|(_, rest)| rest.starts_with('/')) {
        return Err("`HUB_WS_URL` must be a valid url when the hub tunnel is enabled".to_owned());
    }

    Ok(())
}

fn ensure_local_allowed_for(mode: HubAuthMode) -> EmptyResult {
    if !mode.allows_local() {
        err!("LOCAL_LOGIN_DISABLED");
    }
    Ok(())
}

fn ensure_hub_allowed_for(mode: HubAuthMode) -> EmptyResult {
    if !mode.allows_hub() {
        err!("HUB_DISABLED");
    }
    Ok(())
}

pub fn ensure_local_allowed() -> EmptyResult {
    ensure_local_allowed_for(current())
}

pub fn ensure_hub_allowed() -> EmptyResult {
    ensure_hub_allowed_for(current())
}

fn client_config_json_for(mode: HubAuthMode, url: &str, nas_id: &str) -> Value {
    if mode.allows_hub() {
        json!({
            "hubAuthMode": mode.as_str(),
            "hubUrl": url.trim().trim_end_matches('/'),
            "hubNasIdentifier": nas_id,
        })
    } else {
        json!({
            "hubAuthMode": mode.as_str(),
            "hubUrl": Value::Null,
            "hubNasIdentifier": Value::Null,
        })
    }
}

pub fn client_config_json() -> Value {
    client_config_json_for(current(), &CONFIG.hub_url(), &CONFIG.effective_audience_id())
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://hub.nomidocloud.com";

    #[test]
    fn parse_modes() {
        assert_eq!(parse(" Hub_Only ").unwrap(), HubAuthMode::HubOnly);
        assert_eq!(parse("hub_and_local").unwrap(), HubAuthMode::HubAndLocal);
        assert_eq!(parse("local_only").unwrap(), HubAuthMode::LocalOnly);
        assert!(parse("other").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn hub_only_refuses_local() {
        let mode = HubAuthMode::HubOnly;
        assert!(!mode.allows_local());
        assert!(mode.allows_hub());
        let err = ensure_local_allowed_for(mode).unwrap_err();
        assert_eq!(err.message(), "LOCAL_LOGIN_DISABLED");
        assert!(ensure_hub_allowed_for(mode).is_ok());
    }

    #[test]
    fn hub_only_disables_registration() {
        // `Config::is_signup_disabled` (and therefore `disableUserRegistration` in `/api/config`)
        // is forced to true exactly when the parsed configured mode is `HubOnly`.
        let src = include_str!("../../config.rs");
        assert!(src.contains("crate::nomidocloud::hub::mode::parse(&self.hub_auth_mode())"));
        assert!(src.contains("Ok(crate::nomidocloud::hub::mode::HubAuthMode::HubOnly)"));
        assert_eq!(parse(" HUB_ONLY ").unwrap(), HubAuthMode::HubOnly);
        assert_eq!(parse("hub_only").unwrap(), HubAuthMode::HubOnly);
        assert!(!HubAuthMode::HubOnly.allows_local());
        assert!(HubAuthMode::HubAndLocal.allows_local());
        assert!(HubAuthMode::LocalOnly.allows_local());
    }

    #[test]
    fn hub_and_local_allows_both() {
        let mode = HubAuthMode::HubAndLocal;
        assert!(mode.allows_local() && mode.allows_hub());
        assert!(ensure_local_allowed_for(mode).is_ok());
        assert!(ensure_hub_allowed_for(mode).is_ok());
    }

    #[test]
    fn local_only_refuses_hub() {
        let mode = HubAuthMode::LocalOnly;
        assert!(mode.allows_local());
        assert!(!mode.allows_hub());
        assert!(ensure_local_allowed_for(mode).is_ok());
        let err = ensure_hub_allowed_for(mode).unwrap_err();
        assert_eq!(err.message(), "HUB_DISABLED");
    }

    #[test]
    fn validate_hub_settings_local_only_needs_nothing() {
        assert!(validate_hub_settings("local_only", "", "", "").is_ok());
    }

    #[test]
    fn validate_hub_settings_rejects_unknown_mode() {
        assert!(validate_hub_settings("both", URL, "nas", "key").is_err());
    }

    #[test]
    fn validate_hub_settings_requires_https_unless_loopback() {
        for mode in ["hub_only", "hub_and_local"] {
            assert!(validate_hub_settings(mode, URL, "nas", "key").is_ok());
            assert!(validate_hub_settings(mode, "http://hub.nomidocloud.com", "nas", "key").is_err());
            assert!(validate_hub_settings(mode, "ftp://hub.nomidocloud.com", "nas", "key").is_err());
            assert!(validate_hub_settings(mode, "not a url", "nas", "key").is_err());
            assert!(validate_hub_settings(mode, "http://localhost:8080", "nas", "key").is_ok());
            assert!(validate_hub_settings(mode, "http://127.0.0.1:8080", "nas", "key").is_ok());
            assert!(validate_hub_settings(mode, "http://[::1]:8080", "nas", "key").is_ok());
        }
    }

    #[test]
    fn validate_hub_settings_requires_nas_identifier_and_key() {
        assert!(validate_hub_settings("hub_only", URL, "", "key").is_err());
        assert!(validate_hub_settings("hub_only", URL, &"a".repeat(129), "key").is_err());
        assert!(validate_hub_settings("hub_only", URL, &"a".repeat(128), "key").is_ok());
        assert!(validate_hub_settings("hub_only", URL, "nas", "").is_err());
        assert!(validate_hub_settings("hub_and_local", URL, "nas", "  ").is_err());
    }

    #[test]
    fn client_config_json_shape() {
        let hub = client_config_json_for(HubAuthMode::HubOnly, "https://hub.nomidocloud.com/", "nas-1");
        assert_eq!(
            hub,
            json!({"hubAuthMode": "hub_only", "hubUrl": "https://hub.nomidocloud.com", "hubNasIdentifier": "nas-1"})
        );
        let local = client_config_json_for(HubAuthMode::LocalOnly, URL, "nas-1");
        assert_eq!(local, json!({"hubAuthMode": "local_only", "hubUrl": null, "hubNasIdentifier": null}));
        assert!(!hub.to_string().to_lowercase().contains("apikey"));
    }

    #[test]
    fn validate_hub_tunnel_requires_wss_unless_loopback() {
        let wss = "wss://hub.nomidocloud.com/ws/nas";
        for mode in ["hub_only", "hub_and_local"] {
            assert!(validate_hub_tunnel_settings(mode, true, wss).is_ok());
            assert!(validate_hub_tunnel_settings(mode, true, "ws://hub.nomidocloud.com/ws/nas").is_err());
            assert!(validate_hub_tunnel_settings(mode, true, "https://hub.nomidocloud.com/ws/nas").is_err());
            assert!(validate_hub_tunnel_settings(mode, true, "http://localhost:8080/ws/nas").is_err());
            assert!(validate_hub_tunnel_settings(mode, true, "not a url").is_err());
            assert!(validate_hub_tunnel_settings(mode, true, "").is_err());
            assert!(validate_hub_tunnel_settings(mode, true, "wss://").is_err());
            assert!(validate_hub_tunnel_settings(mode, true, "wss:///ws/nas").is_err());
            assert!(validate_hub_tunnel_settings(mode, true, "ws://localhost:8080/ws/nas").is_ok());
            assert!(validate_hub_tunnel_settings(mode, true, "ws://127.0.0.1:8080/ws/nas").is_ok());
            assert!(validate_hub_tunnel_settings(mode, true, "ws://[::1]:8080/ws/nas").is_ok());
        }
    }

    #[test]
    fn tunnel_disabled_in_local_only_or_flag_false() {
        assert!(!is_tunnel_active(HubAuthMode::LocalOnly, true));
        assert!(!is_tunnel_active(HubAuthMode::LocalOnly, false));
        assert!(!is_tunnel_active(HubAuthMode::HubOnly, false));
        assert!(!is_tunnel_active(HubAuthMode::HubAndLocal, false));
        assert!(is_tunnel_active(HubAuthMode::HubOnly, true));
        assert!(is_tunnel_active(HubAuthMode::HubAndLocal, true));

        assert!(validate_hub_tunnel_settings("local_only", true, "not a url").is_ok());
        assert!(validate_hub_tunnel_settings("local_only", false, "").is_ok());
        assert!(validate_hub_tunnel_settings("hub_only", false, "ws://example.com").is_ok());
        assert!(validate_hub_tunnel_settings("hub_and_local", false, "").is_ok());
        assert!(validate_hub_tunnel_settings("invalid", false, "").is_err());
    }

    #[test]
    fn home_mode_defaults_auth_mode_and_data_folder() {
        assert_eq!(effective_hub_auth_mode_for("", None), HubAuthMode::LocalOnly);
        assert_eq!(effective_hub_auth_mode_for("   ", None), HubAuthMode::LocalOnly);
        assert_eq!(effective_hub_auth_mode_for("home-1", None), HubAuthMode::HubOnly);
        assert_eq!(effective_hub_auth_mode_for("home-1", Some("hub_and_local")), HubAuthMode::HubAndLocal);
        assert_eq!(effective_hub_auth_mode_for("home-1", Some("local_only")), HubAuthMode::LocalOnly);

        assert_eq!(crate::config::default_data_folder_for(None), "data");
        assert_eq!(crate::config::default_data_folder_for(Some("")), "data");
        assert_eq!(crate::config::default_data_folder_for(Some("home-1")), "/app-data");
    }

    #[test]
    fn startup_config_in_home_mode_skips_nas_key_and_tunnel() {
        assert!(
            validate_startup_config(
                "home-1",
                "http://home:7781",
                "http://home:7780/oidc/jwks.json",
                "local_only",
                URL,
                "",
                "",
                true,
                "not-a-ws-url",
            )
            .is_ok()
        );
        assert!(
            validate_startup_config(
                "home-1",
                "http://127.0.0.1:7781",
                "http://[::1]:7780/oidc/jwks.json",
                "hub_only",
                "http://localhost:8080",
                "",
                "",
                false,
                "",
            )
            .is_ok()
        );
        assert!(
            validate_startup_config(
                "home-1",
                "http://evil.example.com:7781",
                "http://home:7780/oidc/jwks.json",
                "hub_only",
                URL,
                "",
                "",
                false,
                "",
            )
            .is_err()
        );
        assert!(
            validate_startup_config(
                "home-1",
                "http://home:7781",
                "http://evil.example.com/jwks.json",
                "hub_only",
                URL,
                "",
                "",
                false,
                "",
            )
            .is_err()
        );
        // Non-Home mode still requires NAS identifier and API key when hub enabled.
        assert!(
            validate_startup_config(
                "",
                "http://home:7781",
                "http://home:7780/oidc/jwks.json",
                "hub_only",
                URL,
                "",
                "",
                true,
                "wss://hub.nomidocloud.com/ws/nas",
            )
            .is_err()
        );
    }
}
