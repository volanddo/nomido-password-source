//! Hub token grant (`grant_type=nomidocloud_hub`): field validation and token verification.
//! The grant handler itself (`hub_login`) lives next to `sso_login` in `api/identity.rs`.

use chrono::Utc;

use crate::{
    CONFIG,
    api::{ApiResult, EmptyResult},
    nomidocloud::hub::{
        jwks::key_for_url,
        token::{
            HUB_ISSUER, HubTokenClaims, HubTokenError, REPLAY_STORE, TokenIssuerKind, header_kid, home_issuer,
            peek_issuer, verify_with_key_for_issuer,
        },
    },
};

/// Checks that every field of the hub grant is present; the message names the missing field.
pub fn check_hub_grant_fields(
    hub_token: Option<&String>,
    client_id: Option<&String>,
    scope: Option<&String>,
    device_identifier: bool,
    device_name: Option<&String>,
    device_type: Option<&String>,
) -> Result<(), &'static str> {
    if hub_token.is_none() {
        return Err("hub_token cannot be blank");
    }
    if client_id.is_none() {
        return Err("client_id cannot be blank");
    }
    if scope.is_none() {
        return Err("scope cannot be blank");
    }
    if !device_identifier {
        return Err("device_identifier cannot be blank");
    }
    if device_name.is_none() {
        return Err("device_name cannot be blank");
    }
    if device_type.is_none() {
        return Err("device_type cannot be blank");
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenVerifyTarget {
    pub expected_iss: String,
    pub jwks_url: String,
    pub audience_id: String,
}

pub fn resolve_verify_target(
    issuer_kind: TokenIssuerKind,
    is_home_mode: bool,
    home_id: &str,
    home_jwks_url: &str,
    hub_url: &str,
    nas_id: &str,
) -> Result<TokenVerifyTarget, HubTokenError> {
    let hub_jwks_url = format!("{}/.well-known/jwks.json", hub_url.trim().trim_end_matches('/'));
    match issuer_kind {
        TokenIssuerKind::Home => {
            let id = home_id.trim();
            if !is_home_mode || id.is_empty() {
                return Err(HubTokenError::WrongIssuer);
            }
            Ok(TokenVerifyTarget {
                expected_iss: home_issuer(id),
                jwks_url: home_jwks_url.trim().to_owned(),
                audience_id: id.to_owned(),
            })
        }
        TokenIssuerKind::Hub => Ok(TokenVerifyTarget {
            expected_iss: HUB_ISSUER.to_owned(),
            jwks_url: hub_jwks_url,
            audience_id: if is_home_mode {
                home_id.trim().to_owned()
            } else {
                nas_id.to_owned()
            },
        }),
    }
}

/// Verifies signature and claims of a hub or Home OIDC token; the one-time `jti` is checked by
/// `ensure_jti_unused` and consumed by `consume_jti`. The token is never logged.
pub async fn verify_hub_token(token: &str) -> ApiResult<HubTokenClaims> {
    let kid = match header_kid(token) {
        Ok(kid) => kid,
        Err(e) => err!(e.user_message()),
    };
    let is_home = CONFIG.is_home_mode();
    let home_id = CONFIG.nomido_home_id();
    let issuer_kind = match peek_issuer(token, is_home.then_some(home_id.as_str())) {
        Ok(parsed) => parsed,
        Err(e) => err!(e.user_message()),
    };
    let target = match resolve_verify_target(
        issuer_kind,
        is_home,
        &home_id,
        &CONFIG.home_oidc_jwks_url(),
        &CONFIG.hub_url(),
        &CONFIG.hub_nas_identifier(),
    ) {
        Ok(target) => target,
        Err(e) => err!(e.user_message()),
    };
    let Ok(key) = key_for_url(&target.jwks_url, &kid).await else {
        err!("HUB_TOKEN_INVALID")
    };
    let now = Utc::now().timestamp();
    let claims =
        match verify_with_key_for_issuer(token, &key, &target.expected_iss, &target.audience_id, now) {
            Ok(claims) => claims,
            Err(e) => err!(e.user_message()),
        };
    Ok(claims)
}

/// Read-only replay check, run before any state is written for the user.
pub fn ensure_jti_unused(claims: &HubTokenClaims) -> EmptyResult {
    if REPLAY_STORE.is_used(&claims.jti, Utc::now().timestamp()) {
        err!(HubTokenError::Replayed.user_message());
    }
    Ok(())
}

/// Marks the `jti` as used. Called only once the 2FA / new-device step succeeded, because clients
/// re-POST the same grant with the same `hub_token` plus the second-factor code.
pub fn consume_jti(claims: &HubTokenClaims) -> EmptyResult {
    if let Err(e) = REPLAY_STORE.check_and_insert(&claims.jti, claims.exp, Utc::now().timestamp()) {
        err!(e.user_message());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::AuthMethod;

    fn body<'a>(src: &'a str, signature: &str) -> &'a str {
        let start = src.find(signature).unwrap_or_else(|| panic!("missing {signature}"));
        let rest = &src[start..];
        let end = rest.find("\n}\n").unwrap_or(rest.len());
        &rest[..end]
    }

    #[test]
    fn grant_requires_all_fields() {
        let s = "x".to_owned();
        let ok = |t, c, sc, d, n, ty| check_hub_grant_fields(t, c, sc, d, n, ty);
        assert_eq!(ok(Some(&s), Some(&s), Some(&s), true, Some(&s), Some(&s)), Ok(()));
        assert_eq!(ok(None, Some(&s), Some(&s), true, Some(&s), Some(&s)), Err("hub_token cannot be blank"));
        assert_eq!(ok(Some(&s), None, Some(&s), true, Some(&s), Some(&s)), Err("client_id cannot be blank"));
        assert_eq!(ok(Some(&s), Some(&s), None, true, Some(&s), Some(&s)), Err("scope cannot be blank"));
        assert_eq!(ok(Some(&s), Some(&s), Some(&s), false, Some(&s), Some(&s)), Err("device_identifier cannot be blank"));
        assert_eq!(ok(Some(&s), Some(&s), Some(&s), true, None, Some(&s)), Err("device_name cannot be blank"));
        assert_eq!(ok(Some(&s), Some(&s), Some(&s), true, Some(&s), None), Err("device_type cannot be blank"));
    }

    #[test]
    fn hub_auth_method_scope_is_api_offline_access() {
        assert_eq!(AuthMethod::Hub.scope(), "api offline_access");
        assert!(AuthMethod::Hub.check_scope(Some(&"api offline_access".to_owned())).is_ok());
        assert!(AuthMethod::Hub.check_scope(Some(&"api".to_owned())).is_err());
        assert!(AuthMethod::Hub.check_scope(None).is_err());
        assert_eq!(serde_json::to_string(&AuthMethod::Hub).unwrap(), "\"hub\"");
    }

    #[test]
    fn grant_path_rate_limited() {
        let identity = include_str!("../../api/identity.rs");
        let hub_login = body(identity, "async fn hub_login(");
        let limit = hub_login.find("crate::ratelimit::check_limit_login(&ip.ip)?;").expect("hub_login lacks login limiter");
        let verify = hub_login.find("verify_hub_token(").expect("hub_login lacks token verification");
        assert!(limit < verify, "rate limit must run before token verification");
        assert!(hub_login.contains("AuthMethod::Hub.check_scope("));
    }

    #[test]
    fn jti_consumed_after_twofactor() {
        let identity = include_str!("../../api/identity.rs");
        let hub_login = body(identity, "async fn hub_login(");
        let tf = hub_login.find("twofactor_auth(").expect("hub_login lacks twofactor_auth");
        let consume = hub_login.find("consume_jti(&claims)?;").expect("hub_login lacks consume_jti");
        let tokens = hub_login.find("AuthTokens::new(").expect("hub_login lacks AuthTokens::new");
        assert!(tf < consume && consume < tokens, "jti must be consumed after 2FA and before token issue");
        let src = include_str!("grant.rs");
        assert!(!body(src, "pub async fn verify_hub_token(").contains("check_and_insert"));
    }

    #[test]
    fn jti_checked_before_provisioning() {
        let identity = include_str!("../../api/identity.rs");
        let hub_login = body(identity, "async fn hub_login(");
        let at = |needle: &str| hub_login.find(needle).unwrap_or_else(|| panic!("hub_login lacks {needle}"));
        let (unused, resolve, tf, consume) =
            (at("ensure_jti_unused("), at("resolve_user("), at("twofactor_auth("), at("consume_jti("));
        assert!(unused < resolve && resolve < tf && tf < consume, "jti must be checked before provisioning");
    }

    #[test]
    fn user_api_key_grant_calls_mode_guard() {
        let identity = include_str!("../../api/identity.rs");
        let b = body(identity, "async fn api_key_login(");
        let guard = b.find("crate::nomidocloud::hub::mode::ensure_local_allowed()?;").expect("api_key_login lacks guard");
        let user = b.find("user_api_key_login(").expect("missing user_api_key_login");
        let org = b.find("organization_api_key_login(").expect("missing organization_api_key_login");
        assert!(guard < user, "guard must precede the user API key login");
        assert!(user < org && b[user..org].contains("AuthMethod::OrgApiKey.scope()"), "org API key grant must stay unguarded");
    }

    #[test]
    fn registration_routes_call_mode_guard() {
        let identity = include_str!("../../api/identity.rs");
        let guard = "crate::nomidocloud::hub::mode::ensure_local_allowed()?;";
        for sig in ["async fn register_verification_email(", "async fn register_finish("] {
            let b = body(identity, sig);
            let sig_end = b.find(") ->").unwrap();
            let first = b[sig_end..].split_once("{\n").map(|(_, rest)| rest.trim_start()).unwrap();
            assert!(first.starts_with(guard), "{sig} must start with the local-mode guard");
        }
        assert!(
            identity.contains("\"password\" if !crate::nomidocloud::hub::mode::current().allows_local() => err!(\"LOCAL_LOGIN_DISABLED\"),"),
            "password grant lacks the local-mode guard"
        );
        let auth = include_str!("../../auth.rs");
        assert!(auth.contains("AuthMethod::Password if !crate::nomidocloud::hub::mode::current().allows_local() => err!(\"LOCAL_LOGIN_DISABLED\"),"));
    }

    #[test]
    fn resolve_verify_target_supports_dual_issuers_in_home_mode() {
        let home_target = resolve_verify_target(
            TokenIssuerKind::Home,
            true,
            "home-1",
            "http://home:7780/oidc/jwks.json",
            "https://hub.nomidocloud.com/",
            "",
        )
        .unwrap();
        assert_eq!(home_target.expected_iss, "nomido-home:home-1");
        assert_eq!(home_target.jwks_url, "http://home:7780/oidc/jwks.json");
        assert_eq!(home_target.audience_id, "home-1");

        let hub_in_home = resolve_verify_target(
            TokenIssuerKind::Hub,
            true,
            "home-1",
            "http://home:7780/oidc/jwks.json",
            "https://hub.nomidocloud.com/",
            "",
        )
        .unwrap();
        assert_eq!(hub_in_home.expected_iss, "nomidocloud-hub");
        assert_eq!(hub_in_home.jwks_url, "https://hub.nomidocloud.com/.well-known/jwks.json");
        assert_eq!(hub_in_home.audience_id, "home-1");

        assert_eq!(
            resolve_verify_target(
                TokenIssuerKind::Home,
                false,
                "",
                "http://home:7780/oidc/jwks.json",
                "https://hub.nomidocloud.com",
                "nas-1",
            )
            .unwrap_err(),
            HubTokenError::WrongIssuer
        );
        let hub_in_nas = resolve_verify_target(
            TokenIssuerKind::Hub,
            false,
            "",
            "http://home:7780/oidc/jwks.json",
            "https://hub.nomidocloud.com",
            "nas-1",
        )
        .unwrap();
        assert_eq!(hub_in_nas.audience_id, "nas-1");
    }
}
