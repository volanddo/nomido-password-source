//! Resolution of a verified hub identity to a local user: existing link, link by email,
//! creation without a password hash (zero-knowledge), or refusal.

use chrono::{DateTime, NaiveDateTime, Utc};

use crate::{
    CONFIG,
    api::{ApiResult, EmptyResult},
    db::{
        DbConn,
        models::{HubUser, User, UserId},
    },
    nomidocloud::hub::token::HubTokenClaims,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkDecision {
    Existing,
    LinkByEmail,
    LinkByUuid,
    Create,
    Conflict,
    RegistrationClosed,
    Disabled,
}

pub fn decide_home(
    by_sub: Option<(&User, &HubUser)>,
    by_uuid: Option<(&User, Option<&HubUser>)>,
    by_email: Option<&User>,
    claims_sub: &str,
    signups_allowed: bool,
) -> LinkDecision {
    if let Some((user, _)) = by_sub {
        if &*user.uuid != claims_sub {
            return LinkDecision::Conflict;
        }
        return if user.enabled {
            LinkDecision::Existing
        } else {
            LinkDecision::Disabled
        };
    }
    if let Some((user, existing_link)) = by_uuid {
        if existing_link.is_some_and(|link| link.hub_sub != claims_sub) {
            return LinkDecision::Conflict;
        }
        return if user.enabled {
            LinkDecision::LinkByUuid
        } else {
            LinkDecision::Disabled
        };
    }
    if by_email.is_some() {
        return LinkDecision::Conflict;
    }
    if signups_allowed {
        LinkDecision::Create
    } else {
        LinkDecision::RegistrationClosed
    }
}

pub fn decide(
    by_sub: Option<&User>,
    by_email: Option<(&User, bool /*has other hub link*/)>,
    signups_allowed: bool,
) -> LinkDecision {
    if let Some(user) = by_sub {
        return if user.enabled {
            LinkDecision::Existing
        } else {
            LinkDecision::Disabled
        };
    }
    if let Some((user, has_other_link)) = by_email {
        if !user.enabled {
            return LinkDecision::Disabled;
        }
        let invitation_stub = user.password_hash.is_empty() && user.private_key.is_none();
        if has_other_link || (user.verified_at.is_none() && !invitation_stub) {
            return LinkDecision::Conflict;
        }
        return LinkDecision::LinkByEmail;
    }
    if signups_allowed {
        LinkDecision::Create
    } else {
        LinkDecision::RegistrationClosed
    }
}

pub fn row_from_claims(user_uuid: &UserId, claims: &HubTokenClaims, now: NaiveDateTime) -> HubUser {
    HubUser {
        user_uuid: user_uuid.clone(),
        hub_sub: claims.sub.clone(),
        hub_role: claims.role.clone(),
        ent_pro: claims.ent_pro,
        ent_trial_ends_at: claims.ent_trial_ends_at.and_then(|s| DateTime::from_timestamp(s, 0)).map(|d| d.naive_utc()),
        ent_refreshed_at: now,
        revoked_at: None,
        created_at: now,
    }
}

async fn update_linked_user(mut user: User, claims: &HubTokenClaims, now: NaiveDateTime, conn: &DbConn) -> ApiResult<User> {
    let needs_name = user.name.is_empty();
    if user.verified_at.is_none() || needs_name {
        // The hub/Home verified the email and supplies the display name.
        user.verified_at.get_or_insert(now);
        if needs_name {
            user.name = claims.name.clone();
        }
        user.save(conn).await?;
    }
    Ok(user)
}

/// Canonical (lowercase hyphenated) form of a Home `sub`, or `None` when it is not a strict UUID.
pub fn canonical_home_sub(sub: &str) -> Option<String> {
    crate::nomidocloud::home::storage::validate_uuid(sub)
}

async fn resolve_user_home(claims: &HubTokenClaims, now: NaiveDateTime, conn: &DbConn) -> ApiResult<User> {
    let Some(canonical_sub) = canonical_home_sub(&claims.sub) else {
        err!("HUB_TOKEN_INVALID")
    };
    let mut canonical_claims = claims.clone();
    canonical_claims.sub = canonical_sub;
    let claims = &canonical_claims;
    let by_sub = HubUser::find_by_sub(&claims.sub, conn).await;
    let by_uuid = if by_sub.is_none() {
        User::find_by_uuid(&UserId::from(claims.sub.clone()), conn).await
    } else {
        None
    };
    let by_uuid_link = match &by_uuid {
        Some(user) => HubUser::find_by_user(&user.uuid, conn).await,
        None => None,
    };
    let by_email = if by_sub.is_none() && by_uuid.is_none() {
        User::find_by_mail(&claims.email, conn).await
    } else {
        None
    };

    let decision = decide_home(
        by_sub.as_ref().map(|(u, row)| (u, row)),
        by_uuid.as_ref().map(|u| (u, by_uuid_link.as_ref())),
        by_email.as_ref(),
        &claims.sub,
        CONFIG.hub_signups_allowed(),
    );
    let existing_created_at = by_sub.as_ref().map(|(_, row)| row.created_at);

    let user = match decision {
        LinkDecision::Existing => by_sub.map(|(u, _)| u),
        LinkDecision::LinkByUuid => match by_uuid {
            Some(user) => Some(update_linked_user(user, claims, now, conn).await?),
            None => None,
        },
        LinkDecision::Create => {
            let mut user = User::new_with_uuid(UserId::from(claims.sub.clone()), &claims.email, Some(claims.name.clone()));
            user.verified_at = Some(now);
            user.save(conn).await?;
            Some(user)
        }
        LinkDecision::Conflict | LinkDecision::LinkByEmail => err!("HUB_ACCOUNT_CONFLICT"),
        LinkDecision::RegistrationClosed => err!("REGISTRATION_CLOSED"),
        LinkDecision::Disabled => err!("This user has been disabled"),
    };
    let Some(user) = user else {
        err!("HUB_ACCOUNT_CONFLICT")
    };

    let mut row = row_from_claims(&user.uuid, claims, now);
    if let Some(created_at) = existing_created_at {
        row.created_at = created_at;
    }
    row.save(conn).await?;
    Ok(user)
}

pub async fn resolve_user(claims: &HubTokenClaims, conn: &DbConn) -> ApiResult<User> {
    let now = Utc::now().naive_utc();
    if CONFIG.is_home_mode() {
        return resolve_user_home(claims, now, conn).await;
    }

    let by_sub = HubUser::find_by_sub(&claims.sub, conn).await;
    let by_email_user = if by_sub.is_none() {
        User::find_by_mail(&claims.email, conn).await
    } else {
        None
    };
    let by_email = match &by_email_user {
        Some(user) => Some((user, HubUser::find_by_user(&user.uuid, conn).await.is_some())),
        None => None,
    };

    let decision =
        decide(by_sub.as_ref().map(|(u, _)| u), by_email.as_ref().map(|(u, l)| (*u, *l)), CONFIG.hub_signups_allowed());
    let existing_created_at = by_sub.as_ref().map(|(_, row)| row.created_at);

    let user = match decision {
        LinkDecision::Existing => by_sub.map(|(u, _)| u),
        LinkDecision::LinkByEmail => match by_email_user {
            Some(user) => Some(update_linked_user(user, claims, now, conn).await?),
            None => None,
        },
        LinkDecision::Create => {
            let mut user = User::new(&claims.email, Some(claims.name.clone()));
            user.verified_at = Some(now);
            user.save(conn).await?;
            Some(user)
        }
        LinkDecision::Conflict | LinkDecision::LinkByUuid => err!("HUB_ACCOUNT_CONFLICT"),
        LinkDecision::RegistrationClosed => err!("REGISTRATION_CLOSED"),
        LinkDecision::Disabled => err!("This user has been disabled"),
    };
    let Some(user) = user else {
        err!("HUB_ACCOUNT_CONFLICT")
    };

    let mut row = row_from_claims(&user.uuid, claims, now);
    if let Some(created_at) = existing_created_at {
        row.created_at = created_at;
    }
    row.save(conn).await?;
    Ok(user)
}

/// A user with a `hub_users` row (active or revoked) is never initialised through local registration.
pub fn blocks_local_register(link: Option<&HubUser>) -> bool {
    link.is_some()
}

pub async fn ensure_local_register_allowed(user: &User, conn: &DbConn) -> EmptyResult {
    let link = HubUser::find_by_user(&user.uuid, conn).await;
    if blocks_local_register(link.as_ref()) {
        err!("Registration not allowed or user already exists")
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(enabled: bool) -> User {
        let mut u = User::new("a@example.com", Some("A".to_owned()));
        u.enabled = enabled;
        u.verified_at = Some(Utc::now().naive_utc());
        u
    }

    fn unverified_user() -> User {
        let mut u = user(true);
        u.verified_at = None;
        u.password_hash = vec![1, 2, 3];
        u
    }

    fn claims(trial: Option<i64>) -> HubTokenClaims {
        HubTokenClaims {
            iss: "nomidocloud-hub".into(),
            sub: "sub-1".into(),
            email: "a@example.com".into(),
            name: "A".into(),
            aud: "password:nas".into(),
            role: "admin".into(),
            exp: 0,
            jti: "j".into(),
            product: "password".into(),
            ent_pro: true,
            ent_trial_ends_at: trial,
        }
    }

    #[test]
    fn link_decision_existing_and_disabled() {
        let u = user(true);
        assert_eq!(decide(Some(&u), None, true), LinkDecision::Existing);
        assert_eq!(decide(Some(&u), Some((&u, true)), false), LinkDecision::Existing);
        assert_eq!(decide(Some(&user(false)), None, true), LinkDecision::Disabled);
    }

    #[test]
    fn link_decision_by_email_conflict_create_closed() {
        let u = user(true);
        assert_eq!(decide(None, Some((&u, false)), false), LinkDecision::LinkByEmail);
        assert_eq!(decide(None, Some((&u, true)), true), LinkDecision::Conflict);
        assert_eq!(decide(None, Some((&user(false), false)), true), LinkDecision::Disabled);
        assert_eq!(decide(None, None, true), LinkDecision::Create);
        assert_eq!(decide(None, None, false), LinkDecision::RegistrationClosed);
    }

    #[test]
    fn link_decision_unverified_email_conflict() {
        let u = unverified_user();
        assert_eq!(decide(None, Some((&u, false)), true), LinkDecision::Conflict);
        assert_eq!(decide(None, Some((&u, false)), false), LinkDecision::Conflict);
        let mut disabled = unverified_user();
        disabled.enabled = false;
        assert_eq!(decide(None, Some((&disabled, false)), true), LinkDecision::Disabled);
    }

    #[test]
    fn link_decision_invitation_stub_linked() {
        let mut stub = user(true);
        stub.verified_at = None;
        assert!(stub.password_hash.is_empty() && stub.private_key.is_none());
        assert_eq!(decide(None, Some((&stub, false)), false), LinkDecision::LinkByEmail);
        assert_eq!(decide(None, Some((&stub, true)), true), LinkDecision::Conflict);
        stub.private_key = Some("k".to_owned());
        assert_eq!(decide(None, Some((&stub, false)), true), LinkDecision::Conflict);
    }

    #[test]
    fn row_from_claims() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap().naive_utc();
        let id = UserId::from("u1".to_owned());
        let row = super::row_from_claims(&id, &claims(Some(1_800_086_400)), now);
        assert_eq!(row.user_uuid, id);
        assert_eq!(row.hub_sub, "sub-1");
        assert_eq!(row.hub_role, "admin");
        assert!(row.ent_pro);
        assert_eq!(row.ent_trial_ends_at, DateTime::from_timestamp(1_800_086_400, 0).map(|d| d.naive_utc()));
        assert_eq!(row.ent_refreshed_at, now);
        assert!(row.revoked_at.is_none());
        assert!(super::row_from_claims(&id, &claims(None), now).ent_trial_ends_at.is_none());
    }

    #[test]
    fn hub_linked_blocks_local_register() {
        let now = Utc::now().naive_utc();
        let id = UserId::from("u1".to_owned());
        let row = super::row_from_claims(&id, &claims(None), now);
        assert!(blocks_local_register(Some(&row)));
    }

    #[test]
    fn revoked_hub_link_blocks_local_register() {
        let now = Utc::now().naive_utc();
        let id = UserId::from("u1".to_owned());
        let mut row = super::row_from_claims(&id, &claims(None), now);
        row.revoked_at = Some(now);
        assert!(blocks_local_register(Some(&row)));
    }

    #[test]
    fn unlinked_allows_local_register() {
        assert!(!blocks_local_register(None));
    }

    #[test]
    fn home_sub_is_canonicalised_or_rejected() {
        assert_eq!(
            canonical_home_sub("7C9E6679-7425-40DE-944B-E07FC1F90AE7").as_deref(),
            Some("7c9e6679-7425-40de-944b-e07fc1f90ae7")
        );
        assert_eq!(
            canonical_home_sub("7c9e6679-7425-40de-944b-e07fc1f90ae7").as_deref(),
            Some("7c9e6679-7425-40de-944b-e07fc1f90ae7")
        );
        assert!(canonical_home_sub("sub-1").is_none());
        assert!(canonical_home_sub("7c9e6679742540de944be07fc1f90ae7").is_none());
        assert!(canonical_home_sub("").is_none());
    }

    #[test]
    fn new_user_has_no_password_hash() {
        // `Create` builds the user with `User::new`, which has no password hash (HasMasterPassword=false).
        let u = User::new("a@example.com", Some("A".to_owned()));
        assert_eq!(u.password_hash, Vec::<u8>::new());
        assert!(include_str!("provisioning.rs").contains("user.verified_at = Some(now);"));
    }

    #[test]
    fn new_with_uuid_sets_deterministic_uuid_and_lowercases_email() {
        let id = UserId::from("home-user-uuid-1");
        let u = User::new_with_uuid(id.clone(), "Alice@Example.COM", Some("Alice".to_owned()));
        assert_eq!(u.uuid, id);
        assert_eq!(u.email, "alice@example.com");
        assert_eq!(u.name, "Alice");
        assert_eq!(u.password_hash, Vec::<u8>::new());
    }

    #[test]
    fn decide_home_matches_sub_or_uuid_and_refuses_cross_uuid_email_collision() {
        let now = Utc::now().naive_utc();
        let sub = "sub-1";
        let mut matching = User::new_with_uuid(UserId::from(sub), "a@example.com", Some("A".to_owned()));
        matching.enabled = true;
        let row = super::row_from_claims(&matching.uuid, &claims(None), now);

        assert_eq!(decide_home(Some((&matching, &row)), None, None, sub, true), LinkDecision::Existing);

        // SEC-2: hub_sub pointing to a different user UUID is rejected as conflict.
        let other_uuid = User::new_with_uuid(UserId::from("other-uuid"), "a@example.com", None);
        assert_eq!(decide_home(Some((&other_uuid, &row)), None, None, sub, true), LinkDecision::Conflict);

        let mut disabled = User::new_with_uuid(UserId::from(sub), "a@example.com", None);
        disabled.enabled = false;
        assert_eq!(decide_home(Some((&disabled, &row)), None, None, sub, true), LinkDecision::Disabled);

        // Matched by UUID without HubUser row yet -> LinkByUuid.
        assert_eq!(decide_home(None, Some((&matching, None)), None, sub, false), LinkDecision::LinkByUuid);

        // Matched by UUID that already has a different hub_sub -> Conflict.
        let mut other_claims = claims(None);
        other_claims.sub = "sub-2".to_owned();
        let other_row = super::row_from_claims(&matching.uuid, &other_claims, now);
        assert_eq!(decide_home(None, Some((&matching, Some(&other_row))), None, sub, true), LinkDecision::Conflict);

        // Cross-UUID email collision must always be refused.
        assert_eq!(decide_home(None, None, Some(&other_uuid), sub, true), LinkDecision::Conflict);

        // Fresh user creates with UUID when signups allowed, else RegistrationClosed.
        assert_eq!(decide_home(None, None, None, sub, true), LinkDecision::Create);
        assert_eq!(decide_home(None, None, None, sub, false), LinkDecision::RegistrationClosed);
    }
}
