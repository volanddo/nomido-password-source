//! Internal Home endpoints (`/internal/home-moved`, `/internal/home/users/*`) and their
//! peer/bearer guards.

use std::net::IpAddr;

use chrono::Utc;
use rocket::{
    Data, Request, Route,
    data::ToByteUnit,
    http::Status,
    request::{FromRequest, Outcome},
    serde::json::Json,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    CONFIG, crypto,
    db::{
        DbConn,
        models::{Device, HubUser, User, UserId},
    },
    nomidocloud::home::storage,
    util,
};

const MAX_BODY_BYTES: usize = 16 * 1024;

pub fn routes() -> Vec<Route> {
    routes![post_home_moved, put_home_user, delete_home_user]
}

fn json_error(status: Status, error: &str, message: Option<&str>) -> (Status, Json<Value>) {
    let body = match message {
        Some(msg) => json!({ "error": error, "message": msg }),
        None => json!({ "error": error }),
    };
    (status, Json(body))
}

fn internal_only_response() -> (Status, Json<Value>) {
    json_error(
        Status::Forbidden,
        "INTERNAL_ONLY",
        Some("Internal endpoint is not accessible over external or tunneled connections"),
    )
}

fn unauthorized_response() -> (Status, Json<Value>) {
    json_error(Status::Unauthorized, "UNAUTHORIZED", None)
}

/// Checks whether a request originated directly from a private/loopback socket peer
/// without passing through the WebRTC tunnel.
#[must_use]
pub fn is_internal_peer(remote: Option<IpAddr>, has_tunnel_header: bool) -> bool {
    if has_tunnel_header {
        return false;
    }
    let Some(ip) = remote else {
        return false;
    };
    !util::is_global(ip.to_canonical())
}

/// Constant-time check of `Authorization: Bearer <token>` against a non-empty `expected_token`.
#[must_use]
pub fn verify_provisioning_bearer(auth_header: Option<&str>, expected_token: &str) -> bool {
    if expected_token.is_empty() {
        return false;
    }
    let Some(header) = auth_header else {
        return false;
    };
    let Some((scheme, provided)) = header.trim().split_once(' ') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("bearer") {
        return false;
    }
    let provided = provided.trim();
    if provided.is_empty() {
        return false;
    }
    crypto::ct_eq(provided.as_bytes(), expected_token.as_bytes())
}

/// Headers that only appear on proxied/tunnelled traffic; a direct internal peer never sends them.
const EDGE_HEADERS: [&str; 5] = ["x-webrtc-tunnel", "x-forwarded-for", "x-real-ip", "forwarded", "cf-connecting-ip"];

pub struct InternalPeer;

#[rocket::async_trait]
impl<'r> FromRequest<'r> for InternalPeer {
    type Error = &'static str;

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        let has_tunnel = EDGE_HEADERS.iter().any(|name| req.headers().contains(name));
        let remote_ip = req.remote().map(|addr| addr.ip());
        if is_internal_peer(remote_ip, has_tunnel) {
            Outcome::Success(Self)
        } else {
            Outcome::Error((Status::Forbidden, "INTERNAL_ONLY"))
        }
    }
}

pub struct ProvisioningBearer;

fn extract_single_auth_header<'r>(req: &'r Request<'_>) -> Option<&'r str> {
    let mut values = req.headers().get("authorization");
    match (values.next(), values.next()) {
        (Some(val), None) => Some(val),
        _ => None,
    }
}

#[rocket::async_trait]
impl<'r> FromRequest<'r> for ProvisioningBearer {
    type Error = &'static str;

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        let expected = CONFIG.home_provisioning_token();
        if verify_provisioning_bearer(extract_single_auth_header(req), &expected) {
            Outcome::Success(Self)
        } else {
            Outcome::Error((Status::Unauthorized, "UNAUTHORIZED"))
        }
    }
}

#[derive(Deserialize)]
struct HomeMovedPayload {
    user_uuid: String,
}

#[derive(Deserialize)]
struct UpsertHomeUserPayload {
    #[serde(default)]
    username: Option<String>,
    email: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    role: Option<String>,
}

struct ValidatedUpsertUser {
    email: String,
    name: String,
    role: String,
}

const MAX_NAME_LEN: usize = 128;
const MAX_EMAIL_LEN: usize = 254;

fn is_valid_role(role: &str) -> bool {
    (1..=32).contains(&role.len()) && role.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

fn validate_upsert_payload(payload: &UpsertHomeUserPayload) -> Result<ValidatedUpsertUser, (Status, Json<Value>)> {
    let email = payload.email.trim().to_lowercase();
    if email.is_empty() || email.len() > MAX_EMAIL_LEN || !util::is_valid_email(&email) {
        return Err(json_error(Status::BadRequest, "INVALID_EMAIL", Some("Invalid email address")));
    }
    let too_long = |v: &Option<String>| v.as_deref().is_some_and(|s| s.trim().chars().count() > MAX_NAME_LEN);
    if too_long(&payload.name) || too_long(&payload.username) {
        return Err(json_error(Status::BadRequest, "INVALID_NAME", Some("Name or username is too long")));
    }
    let name = payload
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| payload.username.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or(email.as_str())
        .to_owned();
    let role = payload
        .role
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("member")
        .to_owned();
    if !is_valid_role(&role) {
        return Err(json_error(Status::BadRequest, "INVALID_ROLE", Some("Invalid role")));
    }
    Ok(ValidatedUpsertUser { email, name, role })
}

async fn read_json_body<T: serde::de::DeserializeOwned>(body: Data<'_>) -> Result<T, (Status, Json<Value>)> {
    let bytes = body
        .open(MAX_BODY_BYTES.bytes())
        .into_bytes()
        .await
        .map_err(|_| json_error(Status::BadRequest, "BAD_REQUEST", Some("Failed to read request body")))?;
    if !bytes.is_complete() {
        return Err(json_error(Status::BadRequest, "BAD_REQUEST", Some("Request body too large")));
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| json_error(Status::BadRequest, "BAD_REQUEST", Some("Invalid JSON payload")))
}

#[post("/internal/home-moved", data = "<body>")]
async fn post_home_moved(
    peer: Result<InternalPeer, &'static str>,
    body: Data<'_>,
) -> (Status, Json<Value>) {
    if peer.is_err() {
        return internal_only_response();
    }
    let payload: HomeMovedPayload = match read_json_body(body).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let Some(uid) = storage::validate_uuid(&payload.user_uuid) else {
        return json_error(Status::BadRequest, "INVALID_USER_UUID", Some("Invalid user_uuid"));
    };
    storage::invalidate_and_refresh(&uid).await;
    (Status::Ok, Json(json!({ "ok": true })))
}

#[put("/internal/home/users/<user_id>", data = "<body>")]
async fn put_home_user(
    user_id: &str,
    peer: Result<InternalPeer, &'static str>,
    bearer: Result<ProvisioningBearer, &'static str>,
    body: Data<'_>,
    conn: DbConn,
) -> (Status, Json<Value>) {
    if peer.is_err() {
        return internal_only_response();
    }
    if bearer.is_err() {
        return unauthorized_response();
    }
    let Some(uid) = storage::validate_uuid(user_id) else {
        return json_error(Status::BadRequest, "INVALID_USER_UUID", Some("Invalid user_id"));
    };
    let payload: UpsertHomeUserPayload = match read_json_body(body).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let validated = match validate_upsert_payload(&payload) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let uid_typed = UserId::from(uid.clone());
    let now = Utc::now().naive_utc();

    if let Some((existing_sub_user, _)) = HubUser::find_by_sub(&uid, &conn).await
        && existing_sub_user.uuid != uid_typed
    {
        return json_error(Status::Conflict, "HUB_ACCOUNT_CONFLICT", Some("Home subject already linked to a different user"));
    }

    if let Some(email_owner) = User::find_by_mail(&validated.email, &conn).await
        && email_owner.uuid != uid_typed
    {
        return json_error(Status::Conflict, "EMAIL_CONFLICT", Some("Email already belongs to a different user"));
    }

    let mut user = if let Some(mut existing) = User::find_by_uuid(&uid_typed, &conn).await {
        existing.enabled = true;
        existing.email = validated.email;
        existing.name = validated.name;
        existing.verified_at.get_or_insert(now);
        existing
    } else {
        let mut created = User::new_with_uuid(uid_typed.clone(), &validated.email, Some(validated.name));
        created.verified_at = Some(now);
        created.enabled = true;
        created
    };

    if user.save(&conn).await.is_err() {
        return json_error(Status::InternalServerError, "INTERNAL_ERROR", Some("Failed to persist user"));
    }

    let hub_user = match HubUser::find_by_user(&uid_typed, &conn).await {
        Some(mut existing) => {
            existing.hub_sub = uid;
            existing.hub_role = validated.role;
            existing.revoked_at = None;
            existing
        }
        None => HubUser {
            user_uuid: uid_typed,
            hub_sub: uid,
            hub_role: validated.role,
            ent_pro: true,
            ent_trial_ends_at: None,
            ent_refreshed_at: now,
            revoked_at: None,
            created_at: now,
        },
    };

    if hub_user.save(&conn).await.is_err() {
        return json_error(Status::InternalServerError, "INTERNAL_ERROR", Some("Failed to persist hub user link"));
    }

    (Status::Ok, Json(json!({ "ok": true })))
}

#[delete("/internal/home/users/<user_id>")]
async fn delete_home_user(
    user_id: &str,
    peer: Result<InternalPeer, &'static str>,
    bearer: Result<ProvisioningBearer, &'static str>,
    conn: DbConn,
) -> (Status, Json<Value>) {
    if peer.is_err() {
        return internal_only_response();
    }
    if bearer.is_err() {
        return unauthorized_response();
    }
    let Some(uid) = storage::validate_uuid(user_id) else {
        return json_error(Status::BadRequest, "INVALID_USER_UUID", Some("Invalid user_id"));
    };
    let uid_typed = UserId::from(uid.clone());
    let Some(mut user) = User::find_by_uuid(&uid_typed, &conn).await else {
        return json_error(Status::NotFound, "NOT_FOUND", Some("User not found"));
    };

    user.enabled = false;
    if user.reset_security_stamp(&conn).await.is_err() || user.save(&conn).await.is_err() {
        return json_error(Status::InternalServerError, "INTERNAL_ERROR", Some("Failed to disable user"));
    }
    if Device::delete_all_by_user(&user.uuid, &conn).await.is_err() {
        return json_error(Status::InternalServerError, "INTERNAL_ERROR", Some("Failed to revoke user devices"));
    }
    if let Some(mut hub_user) = HubUser::find_by_user(&uid_typed, &conn).await {
        hub_user.revoked_at = Some(Utc::now().naive_utc());
        if hub_user.save(&conn).await.is_err() {
            return json_error(Status::InternalServerError, "INTERNAL_ERROR", Some("Failed to revoke hub user"));
        }
    }

    storage::invalidate_cached(&uid);
    (Status::Ok, Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rocket::{http::Header, local::asynchronous::Client};

    #[get("/test/internal-peer")]
    fn test_internal_peer(peer: Result<InternalPeer, &'static str>) -> (Status, Json<Value>) {
        let Ok(_guard) = peer else {
            return internal_only_response();
        };
        (Status::Ok, Json(json!({ "ok": true })))
    }

    #[test]
    fn internal_peer_checks_remote_and_tunnel_header() {
        assert!(is_internal_peer(Some("127.0.0.1".parse().unwrap()), false));
        assert!(is_internal_peer(Some("::1".parse().unwrap()), false));
        assert!(is_internal_peer(Some("172.17.0.2".parse().unwrap()), false));
        assert!(is_internal_peer(Some("10.0.0.5".parse().unwrap()), false));
        assert!(is_internal_peer(Some("::ffff:127.0.0.1".parse().unwrap()), false));
        assert!(is_internal_peer(Some("fd00::1".parse().unwrap()), false));

        assert!(!is_internal_peer(None, false));
        assert!(!is_internal_peer(Some("127.0.0.1".parse().unwrap()), true));
        assert!(!is_internal_peer(Some("8.8.8.8".parse().unwrap()), false));
        assert!(!is_internal_peer(Some("::ffff:8.8.8.8".parse().unwrap()), false));
        assert!(!is_internal_peer(Some("2001:4860:4860::8888".parse().unwrap()), false));
    }

    #[test]
    fn provisioning_bearer_constant_time_check() {
        assert!(verify_provisioning_bearer(Some("Bearer secret-token"), "secret-token"));
        assert!(verify_provisioning_bearer(Some("bearer secret-token"), "secret-token"));
        assert!(!verify_provisioning_bearer(Some("Bearer wrong-token"), "secret-token"));
        assert!(!verify_provisioning_bearer(Some("Bearer short"), "secret-token"));
        assert!(!verify_provisioning_bearer(Some("Basic secret-token"), "secret-token"));
        assert!(!verify_provisioning_bearer(Some("Bearer "), "secret-token"));
        assert!(!verify_provisioning_bearer(None, "secret-token"));
        assert!(!verify_provisioning_bearer(Some("Bearer anything"), ""));
    }

    #[test]
    fn upsert_payload_validation_and_defaults() {
        let valid = validate_upsert_payload(&UpsertHomeUserPayload {
            username: Some("alice".to_owned()),
            email: "Alice@Example.com ".to_owned(),
            name: None,
            role: Some("admin".to_owned()),
        })
        .unwrap();
        assert_eq!(valid.email, "alice@example.com");
        assert_eq!(valid.name, "alice");
        assert_eq!(valid.role, "admin");

        assert!(
            validate_upsert_payload(&UpsertHomeUserPayload {
                username: None,
                email: "not-an-email".to_owned(),
                name: None,
                role: None,
            })
            .is_err()
        );
    }

    #[test]
    fn upsert_payload_rejects_oversized_or_malformed_fields() {
        let base = || UpsertHomeUserPayload {
            username: Some("alice".to_owned()),
            email: "alice@example.com".to_owned(),
            name: Some("Alice".to_owned()),
            role: Some("member".to_owned()),
        };
        assert!(validate_upsert_payload(&base()).is_ok());

        let mut p = base();
        p.name = Some("n".repeat(129));
        assert!(validate_upsert_payload(&p).is_err());
        let mut p = base();
        p.username = Some("u".repeat(129));
        assert!(validate_upsert_payload(&p).is_err());
        let mut p = base();
        p.email = format!("{}@example.com", "a".repeat(250));
        assert!(validate_upsert_payload(&p).is_err());
        for bad_role in ["Admin", "mem ber", "role-1", "a".repeat(33).as_str(), "x1"] {
            let mut p = base();
            p.role = Some(bad_role.to_owned());
            assert!(validate_upsert_payload(&p).is_err(), "role {bad_role} must be rejected");
        }
        let mut p = base();
        p.role = Some("org_admin".to_owned());
        assert!(validate_upsert_payload(&p).is_ok());
    }

    #[tokio::test]
    async fn rocket_internal_peer_rejects_proxy_headers() {
        let rocket = rocket::build().mount("/", routes![post_home_moved]);
        let client = Client::tracked(rocket).await.unwrap();
        for name in ["x-forwarded-for", "x-real-ip", "forwarded", "cf-connecting-ip", "x-webrtc-tunnel"] {
            let res = client
                .post("/internal/home-moved")
                .remote("127.0.0.1:1234".parse().unwrap())
                .header(Header::new(name, "203.0.113.9"))
                .body(r#"{"user_uuid":"11111111-2222-3333-4444-555555555555"}"#)
                .dispatch()
                .await;
            assert_eq!(res.status(), Status::Forbidden, "header {name}");
            assert_eq!(res.into_json::<Value>().await.unwrap()["error"], "INTERNAL_ONLY");
        }
    }

    #[tokio::test]
    async fn rocket_internal_peer_and_home_moved_guard() {
        let rocket = rocket::build().mount("/", routes![post_home_moved, test_internal_peer]);
        let client = Client::tracked(rocket).await.unwrap();

        // Missing remote IP -> 403 INTERNAL_ONLY
        let res = client.get("/test/internal-peer").dispatch().await;
        assert_eq!(res.status(), Status::Forbidden);
        let body: Value = res.into_json().await.unwrap();
        assert_eq!(body["error"], "INTERNAL_ONLY");

        // External IP -> 403 INTERNAL_ONLY
        let res = client
            .post("/internal/home-moved")
            .remote("8.8.8.8:443".parse().unwrap())
            .body(r#"{"user_uuid":"11111111-2222-3333-4444-555555555555"}"#)
            .dispatch()
            .await;
        assert_eq!(res.status(), Status::Forbidden);
        assert_eq!(res.into_json::<Value>().await.unwrap()["error"], "INTERNAL_ONLY");

        // Tunnel header from loopback -> 403 INTERNAL_ONLY
        let res = client
            .post("/internal/home-moved")
            .remote("127.0.0.1:1234".parse().unwrap())
            .header(Header::new("x-webrtc-tunnel", "true"))
            .body(r#"{"user_uuid":"11111111-2222-3333-4444-555555555555"}"#)
            .dispatch()
            .await;
        assert_eq!(res.status(), Status::Forbidden);

        // Private peer + invalid UUID -> 400
        let res = client
            .post("/internal/home-moved")
            .remote("172.17.0.3:5000".parse().unwrap())
            .body(r#"{"user_uuid":"bad-uuid"}"#)
            .dispatch()
            .await;
        assert_eq!(res.status(), Status::BadRequest);

        // Private peer + valid UUID -> 200 {"ok":true}
        let res = client
            .post("/internal/home-moved")
            .remote("127.0.0.1:5000".parse().unwrap())
            .body(r#"{"user_uuid":"11111111-2222-3333-4444-555555555555"}"#)
            .dispatch()
            .await;
        assert_eq!(res.status(), Status::Ok);
        assert_eq!(res.into_json::<Value>().await.unwrap(), json!({ "ok": true }));
    }

    #[test]
    fn routes_exports_three_internal_endpoints() {
        let exported = routes();
        assert_eq!(exported.len(), 3);
    }
}
