//! Verification of the Nomidocloud hub SSO token (contract C-4): RS256 only, `kid` required,
//! issuer, audience and product checks, 10 s leeway on `exp`, one-time `jti`.

use std::{collections::HashSet, sync::LazyLock};

use dashmap::{DashMap, mapref::entry::Entry};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, errors::ErrorKind};
use serde::Deserialize;

pub const HUB_ISSUER: &str = "nomidocloud-hub";
const HUB_PRODUCT: &str = "password";
const EXP_LEEWAY_SECONDS: i64 = 10;

pub fn home_issuer(home_id: &str) -> String {
    format!("nomido-home:{}", home_id.trim())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenIssuerKind {
    Hub,
    Home,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HubTokenClaims {
    pub iss: String,
    pub sub: String,
    pub email: String,
    pub name: String,
    pub aud: String,
    #[serde(default)]
    pub role: String,
    pub exp: i64,
    pub jti: String,
    pub product: String,
    #[serde(default)]
    pub ent_pro: bool,
    pub ent_trial_ends_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubTokenError {
    Malformed,
    UnsupportedAlg,
    MissingKid,
    BadSignature,
    WrongIssuer,
    WrongAudience,
    WrongProduct,
    Expired,
    Replayed,
}

impl HubTokenError {
    /// User-facing error code. Never carries token content.
    pub fn user_message(&self) -> &'static str {
        match self {
            HubTokenError::WrongAudience => "HUB_AUDIENCE_MISMATCH",
            HubTokenError::Replayed => "HUB_TOKEN_REPLAYED",
            _ => "HUB_TOKEN_INVALID",
        }
    }
}

/// Returns the `kid` of a token whose header declares RS256.
pub fn header_kid(token: &str) -> Result<String, HubTokenError> {
    let header = decode_header(token).map_err(|_| HubTokenError::Malformed)?;
    if header.alg != Algorithm::RS256 {
        return Err(HubTokenError::UnsupportedAlg);
    }
    match header.kid {
        Some(kid) if !kid.is_empty() => Ok(kid),
        _ => Err(HubTokenError::MissingKid),
    }
}

#[derive(Deserialize)]
struct UnverifiedIssuer {
    iss: String,
}

/// Peeks the unverified `iss` claim after validating the RS256 header and `kid`, classifying it
/// as either the central Hub issuer or `nomido-home:<home_id>` when in Home mode.
pub fn peek_issuer(token: &str, home_id: Option<&str>) -> Result<TokenIssuerKind, HubTokenError> {
    header_kid(token)?;
    let mut parts = token.split('.');
    let (Some(_), Some(payload_b64), Some(_), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return Err(HubTokenError::Malformed);
    };
    let payload_bytes = data_encoding::BASE64URL_NOPAD
        .decode(payload_b64.as_bytes())
        .map_err(|_| HubTokenError::Malformed)?;
    let unverified: UnverifiedIssuer =
        serde_json::from_slice(&payload_bytes).map_err(|_| HubTokenError::Malformed)?;

    if unverified.iss == HUB_ISSUER {
        return Ok(TokenIssuerKind::Hub);
    }
    if let Some(id) = home_id.map(str::trim).filter(|id| !id.is_empty())
        && unverified.iss == home_issuer(id)
    {
        return Ok(TokenIssuerKind::Home);
    }
    Err(HubTokenError::WrongIssuer)
}

/// Verifies signature and claims of `token` with `key` against `expected_iss` and `password:<aud_id>`.
/// `now` is the Unix time in seconds.
pub fn verify_with_key_for_issuer(
    token: &str,
    key: &DecodingKey,
    expected_iss: &str,
    aud_id: &str,
    now: i64,
) -> Result<HubTokenClaims, HubTokenError> {
    header_kid(token)?;

    let mut validation = Validation::new(Algorithm::RS256);
    validation.leeway = EXP_LEEWAY_SECONDS as u64;
    validation.validate_exp = false;
    validation.validate_nbf = false;
    validation.validate_aud = false;
    validation.required_spec_claims = HashSet::from(["exp".to_owned()]);

    let data = decode::<HubTokenClaims>(token, key, &validation).map_err(|e| match e.kind() {
        ErrorKind::InvalidAlgorithm | ErrorKind::InvalidAlgorithmName => HubTokenError::UnsupportedAlg,
        ErrorKind::InvalidSignature | ErrorKind::InvalidRsaKey(_) | ErrorKind::InvalidKeyFormat => {
            HubTokenError::BadSignature
        }
        _ => HubTokenError::Malformed,
    })?;
    let claims = data.claims;

    if claims.exp.saturating_add(EXP_LEEWAY_SECONDS) < now {
        return Err(HubTokenError::Expired);
    }
    if claims.iss != expected_iss {
        return Err(HubTokenError::WrongIssuer);
    }
    if !claims.aud.eq_ignore_ascii_case(&format!("{HUB_PRODUCT}:{aud_id}")) {
        return Err(HubTokenError::WrongAudience);
    }
    if claims.product != HUB_PRODUCT {
        return Err(HubTokenError::WrongProduct);
    }

    Ok(claims)
}

/// Verifies signature and claims of `token` with `key` for the central Hub issuer.
#[cfg(test)]
pub fn verify_with_key(
    token: &str,
    key: &DecodingKey,
    nas_identifier: &str,
    now: i64,
) -> Result<HubTokenClaims, HubTokenError> {
    verify_with_key_for_issuer(token, key, HUB_ISSUER, nas_identifier, now)
}

/// In-memory one-time store of accepted `jti` values, kept until their `exp`.
pub struct ReplayStore(DashMap<String, i64>);

impl ReplayStore {
    pub fn new() -> Self {
        ReplayStore(DashMap::new())
    }

    pub fn check_and_insert(&self, jti: &str, exp: i64, now: i64) -> Result<(), HubTokenError> {
        // Keep entries while the token could still pass `verify_with_key` (exp + leeway).
        self.0.retain(|_, stored_exp| stored_exp.saturating_add(EXP_LEEWAY_SECONDS) >= now);
        match self.0.entry(jti.to_owned()) {
            Entry::Occupied(_) => Err(HubTokenError::Replayed),
            Entry::Vacant(slot) => {
                slot.insert(exp);
                Ok(())
            }
        }
    }

    /// Read-only: true when `jti` was consumed and the token could still pass `verify_with_key`.
    pub fn is_used(&self, jti: &str, now: i64) -> bool {
        self.0.get(jti).is_some_and(|exp| exp.saturating_add(EXP_LEEWAY_SECONDS) >= now)
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.0.len()
    }
}

pub static REPLAY_STORE: LazyLock<ReplayStore> = LazyLock::new(ReplayStore::new);

#[cfg(test)]
pub(crate) mod tests {
    // The RSA keys loaded below are test fixtures: they sign nothing outside unit tests.
    use super::*;
    use jsonwebtoken::{EncodingKey, Header};
    use serde_json::{Value, json};

    pub(crate) const FIXTURE_PRIVATE_PEM: &str = include_str!("test_fixtures/hub_test_rsa_private.pem");
    pub(crate) const FIXTURE_PUBLIC_PEM: &str = include_str!("test_fixtures/hub_test_rsa_public.pem");

    const NAS: &str = "NAS-Home-01";
    const NOW: i64 = 1_800_000_000;

    fn claims_json() -> Value {
        json!({
            "iss": "nomidocloud-hub", "sub": "11111111-2222-3333-4444-555555555555",
            "email": "a@example.com", "name": "alice", "aud": format!("password:{NAS}"),
            "role": "member", "iat": NOW, "exp": NOW + 300, "jti": "jti-1",
            "product": "password", "ent_pro": false, "ent_trial_ends_at": NOW + 1000,
        })
    }

    fn sign_with(alg: Algorithm, kid: Option<&str>, claims: &Value) -> String {
        let mut header = Header::new(alg);
        header.kid = kid.map(str::to_owned);
        let key = EncodingKey::from_rsa_pem(FIXTURE_PRIVATE_PEM.as_bytes()).unwrap();
        jsonwebtoken::encode(&header, claims, &key).unwrap()
    }

    fn sign(claims: &Value) -> String {
        sign_with(Algorithm::RS256, Some("k1"), claims)
    }

    fn pub_key() -> DecodingKey {
        DecodingKey::from_rsa_pem(FIXTURE_PUBLIC_PEM.as_bytes()).unwrap()
    }

    fn verify(token: &str) -> Result<HubTokenClaims, HubTokenError> {
        verify_with_key(token, &pub_key(), NAS, NOW)
    }

    fn with(field: &str, value: Value) -> Value {
        let mut c = claims_json();
        c[field] = value;
        c
    }

    fn b64(v: &Value) -> String {
        data_encoding::BASE64URL_NOPAD.encode(v.to_string().as_bytes())
    }

    #[test]
    fn valid_token_accepted() {
        let claims = verify(&sign(&claims_json())).unwrap();
        assert_eq!(claims.sub, "11111111-2222-3333-4444-555555555555");
        assert_eq!(claims.email, "a@example.com");
        assert_eq!(claims.role, "member");
        assert!(!claims.ent_pro);
        assert_eq!(claims.ent_trial_ends_at, Some(NOW + 1000));
        assert_eq!(header_kid(&sign(&claims_json())).unwrap(), "k1");
    }

    #[test]
    fn audience_is_case_insensitive() {
        let token = sign(&with("aud", json!("PASSWORD:nas-home-01")));
        assert!(verify(&token).is_ok());
    }

    #[test]
    fn wrong_audience_rejected() {
        let err = verify(&sign(&with("aud", json!("password:other-nas")))).unwrap_err();
        assert_eq!(err, HubTokenError::WrongAudience);
        assert_eq!(err.user_message(), "HUB_AUDIENCE_MISMATCH");
    }

    #[test]
    fn photo_audience_rejected() {
        let err = verify(&sign(&with("aud", json!(format!("photo:{NAS}"))))).unwrap_err();
        assert_eq!(err, HubTokenError::WrongAudience);
    }

    #[test]
    fn wrong_product_rejected() {
        let err = verify(&sign(&with("product", json!("photo")))).unwrap_err();
        assert_eq!(err, HubTokenError::WrongProduct);
        assert_eq!(err.user_message(), "HUB_TOKEN_INVALID");
    }

    #[test]
    fn wrong_issuer_rejected() {
        let err = verify(&sign(&with("iss", json!("someone-else")))).unwrap_err();
        assert_eq!(err, HubTokenError::WrongIssuer);
    }

    #[test]
    fn expired_token_rejected() {
        // 11 s past `exp` is outside the 10 s leeway, 10 s past is still accepted.
        let token = sign(&with("exp", json!(NOW - 11)));
        assert_eq!(verify(&token).unwrap_err(), HubTokenError::Expired);
        let token = sign(&with("exp", json!(NOW - 10)));
        assert!(verify(&token).is_ok());
    }

    #[test]
    fn missing_kid_rejected() {
        let token = sign_with(Algorithm::RS256, None, &claims_json());
        assert_eq!(header_kid(&token).unwrap_err(), HubTokenError::MissingKid);
        assert_eq!(verify(&token).unwrap_err(), HubTokenError::MissingKid);
    }

    #[test]
    fn hs256_rejected() {
        let header = Header {
            kid: Some("k1".to_owned()),
            ..Header::new(Algorithm::HS256)
        };
        let token = jsonwebtoken::encode(&header, &claims_json(), &EncodingKey::from_secret(b"secret")).unwrap();
        assert_eq!(header_kid(&token).unwrap_err(), HubTokenError::UnsupportedAlg);
        assert_eq!(verify(&token).unwrap_err(), HubTokenError::UnsupportedAlg);
    }

    #[test]
    fn alg_none_rejected() {
        let header = b64(&json!({"alg": "none", "typ": "JWT", "kid": "k1"}));
        let unsigned = format!("{header}.{}.", b64(&claims_json()));
        assert!(header_kid(&unsigned).is_err());
        assert!(verify(&unsigned).is_err());
        let with_sig = format!("{header}.{}.AAAA", b64(&claims_json()));
        assert!(verify(&with_sig).is_err());
    }

    #[test]
    fn bad_signature_rejected() {
        let token = sign(&claims_json());
        let mut parts: Vec<&str> = token.split('.').collect();
        let tampered_payload = b64(&with("email", json!("evil@example.com")));
        parts[1] = &tampered_payload;
        assert_eq!(verify(&parts.join(".")).unwrap_err(), HubTokenError::BadSignature);
    }

    #[test]
    fn garbage_rejected() {
        assert_eq!(verify("not-a-token").unwrap_err(), HubTokenError::Malformed);
    }

    #[test]
    fn replayed_jti_rejected() {
        let store = ReplayStore::new();
        assert!(store.check_and_insert("jti-a", NOW + 300, NOW).is_ok());
        assert_eq!(store.check_and_insert("jti-a", NOW + 300, NOW + 1).unwrap_err(), HubTokenError::Replayed);
        assert!(store.check_and_insert("jti-b", NOW + 300, NOW + 1).is_ok());
        assert_eq!(HubTokenError::Replayed.user_message(), "HUB_TOKEN_REPLAYED");
    }

    #[test]
    fn is_used_reports_consumed_jti() {
        let store = ReplayStore::new();
        assert!(!store.is_used("jti-u", NOW));
        store.check_and_insert("jti-u", NOW + 300, NOW).unwrap();
        assert!(store.is_used("jti-u", NOW + 1));
        assert!(!store.is_used("other", NOW + 1));
        assert!(store.is_used("jti-u", NOW + 300 + EXP_LEEWAY_SECONDS));
        assert!(!store.is_used("jti-u", NOW + 300 + EXP_LEEWAY_SECONDS + 1));
    }

    #[test]
    fn replay_store_purges_expired() {
        let store = ReplayStore::new();
        store.check_and_insert("old", NOW + 10, NOW).unwrap();
        store.check_and_insert("kept", NOW + 1000, NOW).unwrap();
        assert_eq!(store.len(), 2);
        // `old` expired: purged on the next call and accepted again.
        store.check_and_insert("fresh", NOW + 1000, NOW + 21).unwrap();
        assert_eq!(store.len(), 2);
        assert!(store.check_and_insert("old", NOW + 2000, NOW + 22).is_ok());

        // Within the leeway window an expired entry still blocks a replay, beyond it is purged.
        let store = ReplayStore::new();
        store.check_and_insert("recent", NOW - 5, NOW - 100).unwrap();
        store.check_and_insert("stale", NOW - 11, NOW - 100).unwrap();
        assert_eq!(store.check_and_insert("recent", NOW + 300, NOW).unwrap_err(), HubTokenError::Replayed);
        assert!(store.check_and_insert("stale", NOW + 300, NOW).is_ok());
    }

    #[test]
    fn fixture_keys_test_only() {
        let hub_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/nomidocloud/hub");
        let fixture_dir = hub_dir.join("test_fixtures");
        let mut names: Vec<String> = std::fs::read_dir(&fixture_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["hub_test_rsa_private.pem", "hub_test_rsa_public.pem"]);

        let needle = ["test_fixtures", "/hub_test_rsa"].concat();
        let mut stack = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let src = std::fs::read_to_string(&path).unwrap();
                    let marker = ["#[cfg(", "test)]"].concat();
                    for (idx, _) in src.match_indices(&needle) {
                        let first_test = src.find(&marker).unwrap_or(usize::MAX);
                        assert!(
                            path.starts_with(&hub_dir) && idx > first_test,
                            "fixture key referenced outside a cfg(test) section: {}",
                            path.display()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn peek_issuer_and_verify_dual_issuers() {
        let home_id = "home-abc-123";
        let hub_tok = sign(&claims_json());
        assert_eq!(peek_issuer(&hub_tok, None).unwrap(), TokenIssuerKind::Hub);
        assert_eq!(peek_issuer(&hub_tok, Some(home_id)).unwrap(), TokenIssuerKind::Hub);

        let mut home_claims = claims_json();
        home_claims["iss"] = json!(home_issuer(home_id));
        home_claims["aud"] = json!(format!("password:{home_id}"));
        let home_tok = sign(&home_claims);

        assert_eq!(peek_issuer(&home_tok, Some(home_id)).unwrap(), TokenIssuerKind::Home);
        assert_eq!(peek_issuer(&home_tok, Some("other-home")).unwrap_err(), HubTokenError::WrongIssuer);
        assert_eq!(peek_issuer(&home_tok, None).unwrap_err(), HubTokenError::WrongIssuer);

        let verified = verify_with_key_for_issuer(&home_tok, &pub_key(), &home_issuer(home_id), home_id, NOW).unwrap();
        assert_eq!(verified.iss, "nomido-home:home-abc-123");
        assert_eq!(verified.aud, "password:home-abc-123");

        let mut hub_for_home = claims_json();
        hub_for_home["aud"] = json!(format!("PASSWORD:{home_id}"));
        let hub_for_home_tok = sign(&hub_for_home);
        assert!(verify_with_key_for_issuer(&hub_for_home_tok, &pub_key(), HUB_ISSUER, home_id, NOW).is_ok());
        assert_eq!(
            verify_with_key_for_issuer(&home_tok, &pub_key(), HUB_ISSUER, home_id, NOW).unwrap_err(),
            HubTokenError::WrongIssuer
        );
    }
}
