//! Entitlement lock for hub-linked users: a user whose trial ended without a Pro subscription
//! can read, edit and delete items but not create new ones. Local users are never locked.

use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};
use serde_json::{Value, json};

use crate::{
    api::EmptyResult,
    db::{
        DbConn,
        models::{HubUser, User},
    },
};

pub fn is_locked(row: Option<&HubUser>, now: NaiveDateTime) -> bool {
    match row {
        None => false,
        Some(row) => row.revoked_at.is_some() || (!row.ent_pro && row.ent_trial_ends_at.is_none_or(|ends| now > ends)),
    }
}

fn guard(row: Option<&HubUser>, now: NaiveDateTime) -> EmptyResult {
    if is_locked(row, now) {
        err_code!("ENTITLEMENT_REQUIRED", 403);
    }
    Ok(())
}

pub async fn ensure_can_create_items(user: &User, conn: &DbConn) -> EmptyResult {
    let row = HubUser::find_by_user(&user.uuid, conn).await;
    guard(row.as_ref(), Utc::now().naive_utc())
}

pub fn profile_json(row: Option<&HubUser>, now: NaiveDateTime) -> Value {
    match row {
        None => Value::Null,
        Some(row) => json!({
            "locked": is_locked(Some(row), now),
            "pro": row.ent_pro,
            "trialEndsAt": row
                .ent_trial_ends_at
                .map(|t| DateTime::<Utc>::from_naive_utc_and_offset(t, Utc).to_rfc3339_opts(SecondsFormat::Secs, true)),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::models::UserId;
    use chrono::TimeDelta;

    fn now() -> NaiveDateTime {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap().naive_utc()
    }

    fn row(pro: bool, trial: Option<NaiveDateTime>) -> HubUser {
        HubUser {
            user_uuid: UserId::from("u1".to_owned()),
            hub_sub: "sub-1".to_owned(),
            hub_role: "user".to_owned(),
            ent_pro: pro,
            ent_trial_ends_at: trial,
            ent_refreshed_at: now(),
            revoked_at: None,
            created_at: now(),
        }
    }

    #[test]
    fn pro_never_locked() {
        assert!(!is_locked(Some(&row(true, None)), now()));
        assert!(!is_locked(Some(&row(true, Some(now() - TimeDelta::days(5)))), now()));
    }

    #[test]
    fn trial_running_unlocked() {
        assert!(!is_locked(Some(&row(false, Some(now() + TimeDelta::days(1)))), now()));
    }

    #[test]
    fn trial_ended_locked() {
        assert!(is_locked(Some(&row(false, Some(now() - TimeDelta::seconds(1)))), now()));
    }

    #[test]
    fn never_started_locked() {
        assert!(is_locked(Some(&row(false, None)), now()));
    }

    #[test]
    fn revoked_never_unlocked() {
        let mut pro = row(true, None);
        pro.revoked_at = Some(now());
        assert!(is_locked(Some(&pro), now()));
        let mut trial = row(false, Some(now() + TimeDelta::days(1)));
        trial.revoked_at = Some(now());
        assert!(is_locked(Some(&trial), now()));
        assert_eq!(profile_json(Some(&trial), now())["locked"], true);
    }

    #[test]
    fn local_user_never_locked() {
        assert!(!is_locked(None, now()));
    }

    #[test]
    fn creation_guard_error_shape() {
        let err = guard(Some(&row(false, None)), now()).unwrap_err();
        assert_eq!(err.message(), "ENTITLEMENT_REQUIRED");
        assert!(err.to_string().contains("\"message\":\"ENTITLEMENT_REQUIRED\""));
        // The status code field is private to the error module: pin it at the source.
        assert!(include_str!("entitlement.rs").contains("err_code!(\"ENTITLEMENT_REQUIRED\", 403)"));
        assert!(guard(None, now()).is_ok());
        assert!(guard(Some(&row(true, None)), now()).is_ok());
    }

    fn body<'a>(src: &'a str, signature: &str) -> &'a str {
        let start = src.find(signature).unwrap_or_else(|| panic!("missing {signature}"));
        let rest = &src[start..];
        let end = rest.find("\n}\n").unwrap_or(rest.len());
        &rest[..end]
    }

    #[test]
    fn creation_routes_call_guard() {
        let ciphers = include_str!("../../api/core/ciphers.rs");
        let orgs = include_str!("../../api/core/organizations.rs");
        let call = "crate::nomidocloud::hub::entitlement::ensure_can_create_items(&headers.user, &conn).await?;";
        for sig in ["async fn post_ciphers_create(", "async fn post_ciphers(", "async fn post_ciphers_import("] {
            assert!(body(ciphers, sig).contains(call), "{sig} lacks the entitlement guard");
        }
        assert!(body(orgs, "async fn post_org_import(").contains(call));
        // `/ciphers/admin` delegates to the guarded create handler.
        assert!(body(ciphers, "async fn post_ciphers_admin(").contains("post_ciphers_create("));
    }

    #[test]
    fn profile_json_shape() {
        assert_eq!(profile_json(None, now()), Value::Null);
        let ends = DateTime::from_timestamp(1_800_086_400, 0).unwrap().naive_utc();
        let v = profile_json(Some(&row(false, Some(ends))), now());
        assert_eq!(v["locked"], false);
        assert_eq!(v["pro"], false);
        assert_eq!(v["trialEndsAt"], "2027-01-16T08:00:00Z");
        let v = profile_json(Some(&row(false, None)), now());
        assert_eq!(v["locked"], true);
        assert!(v["trialEndsAt"].is_null());
    }

    #[test]
    fn hub_user_row_roundtrip_fields() {
        let r = row(true, None);
        let copy = r.clone();
        assert_eq!(copy.user_uuid, r.user_uuid);
        assert_eq!(copy.hub_sub, "sub-1");
        assert_eq!(copy.hub_role, "user");
        assert!(copy.ent_pro && copy.revoked_at.is_none() && copy.ent_trial_ends_at.is_none());
    }
}
