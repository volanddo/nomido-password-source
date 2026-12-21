//! Scheduled refresh of the hub entitlements: pulls the family members of this NAS from the hub
//! and updates (or revokes) the stored `hub_users` rows.

use chrono::{DateTime, NaiveDateTime, Utc};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Method;
use serde::Deserialize;
use std::time::Duration;

use crate::{
    CONFIG,
    db::{
        DbConn, DbPool,
        models::{Device, HubUser, UserId},
    },
    http_client::make_http_request,
};

#[derive(Deserialize)]
pub struct NasEntitlements {
    pub members: Vec<MemberEntitlement>,
}

#[derive(Deserialize)]
pub struct MemberEntitlement {
    pub hub_user_id: String,
    pub ent_pro: bool,
    pub ent_trial_ends_at: Option<i64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RowUpdate {
    Refresh {
        user_uuid: UserId,
        ent_pro: bool,
        ent_trial_ends_at: Option<i64>,
    },
    Revoke {
        user_uuid: UserId,
    },
}

/// Entitlements URL of this NAS. The API key never appears in the URL.
pub fn request_url(hub_url: &str, nas_id: &str) -> String {
    format!(
        "{}/api/family/nas/{}/entitlements",
        hub_url.trim_end_matches('/'),
        utf8_percent_encode(nas_id, NON_ALPHANUMERIC)
    )
}

/// Only non-revoked rows are considered: a listed member refreshes its row, an unlisted one is revoked.
pub fn plan_updates(rows: &[HubUser], members: &[MemberEntitlement]) -> Vec<RowUpdate> {
    rows.iter()
        .filter(|row| row.revoked_at.is_none())
        .map(|row| match members.iter().find(|m| m.hub_user_id == row.hub_sub) {
            Some(m) => RowUpdate::Refresh {
                user_uuid: row.user_uuid.clone(),
                ent_pro: m.ent_pro,
                ent_trial_ends_at: m.ent_trial_ends_at,
            },
            None => RowUpdate::Revoke {
                user_uuid: row.user_uuid.clone(),
            },
        })
        .collect()
}

/// A failed fetch (non-200 status or unparsable body) yields no updates, so stored values are kept.
/// Logs only the HTTP status or "parse error", never the key, URL or body.
fn plan_from_response(status: u16, body: &[u8], rows: &[HubUser]) -> Vec<RowUpdate> {
    if status != 200 {
        warn!("Hub entitlement refresh failed: HTTP status {status}");
        return Vec::new();
    }
    match serde_json::from_slice::<NasEntitlements>(body) {
        Ok(parsed) if parsed.members.is_empty() => {
            warn!("Hub entitlement refresh failed: empty member list");
            Vec::new()
        }
        Ok(parsed) => plan_updates(rows, &parsed.members),
        Err(_) => {
            warn!("Hub entitlement refresh failed: parse error");
            Vec::new()
        }
    }
}

async fn get_body(url: &str) -> Result<(u16, Vec<u8>), &'static str> {
    let request = make_http_request(Method::GET, url)
        .map_err(|_| "request error")?
        .bearer_auth(CONFIG.hub_api_key())
        .timeout(Duration::from_secs(15));
    let response = request.send().await.map_err(|_| "request error")?;
    let status = response.status().as_u16();
    let body = response.bytes().await.map_err(|_| "read error")?;
    Ok((status, body.to_vec()))
}

async fn fetch(rows: &[HubUser]) -> Vec<RowUpdate> {
    let url = request_url(&CONFIG.hub_url(), &CONFIG.hub_nas_identifier());
    match get_body(&url).await {
        Ok((status, body)) => plan_from_response(status, &body, rows),
        Err(reason) => {
            warn!("Hub entitlement refresh failed: {reason}");
            Vec::new()
        }
    }
}

fn apply(row: &mut HubUser, update: &RowUpdate, now: NaiveDateTime) {
    match update {
        RowUpdate::Refresh {
            ent_pro,
            ent_trial_ends_at,
            ..
        } => {
            row.ent_pro = *ent_pro;
            row.ent_trial_ends_at = ent_trial_ends_at.and_then(|s| DateTime::from_timestamp(s, 0)).map(|d| d.naive_utc());
            row.ent_refreshed_at = now;
        }
        RowUpdate::Revoke {
            ..
        } => row.revoked_at = Some(now),
    }
}

/// Revoke deletes the devices FIRST and marks `revoked_at` only when that succeeded, so a failed
/// delete leaves the row active and the next run retries.
async fn persist(row: &mut HubUser, update: &RowUpdate, now: NaiveDateTime, conn: &DbConn) {
    if matches!(update, RowUpdate::Revoke { .. }) && Device::delete_all_by_user(&row.user_uuid, conn).await.is_err() {
        error!("Failed to delete devices of a revoked hub user");
        return;
    }
    apply(row, update, now);
    if row.save(conn).await.is_err() {
        error!("Failed to save hub entitlement update");
    }
}

pub async fn refresh_entitlements_job(pool: DbPool) {
    if !crate::nomidocloud::hub::mode::current().allows_hub() {
        return;
    }
    let Ok(conn) = pool.get().await else {
        error!("Failed to get DB connection while refreshing hub entitlements");
        return;
    };
    let rows = HubUser::find_all_active(&conn).await;
    if rows.is_empty() {
        return;
    }
    let now = Utc::now().naive_utc();
    for update in fetch(&rows).await {
        let uuid = match &update {
            RowUpdate::Refresh {
                user_uuid,
                ..
            }
            | RowUpdate::Revoke {
                user_uuid,
            } => user_uuid,
        };
        let Some(mut row) = rows.iter().find(|r| &r.user_uuid == uuid).cloned() else {
            continue;
        };
        persist(&mut row, &update, now, &conn).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(uuid: &str, sub: &str, revoked: Option<NaiveDateTime>) -> HubUser {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap().naive_utc();
        HubUser {
            user_uuid: UserId::from(uuid),
            hub_sub: sub.to_owned(),
            hub_role: "member".to_owned(),
            ent_pro: false,
            ent_trial_ends_at: None,
            ent_refreshed_at: now,
            revoked_at: revoked,
            created_at: now,
        }
    }

    fn member(id: &str, pro: bool, trial: Option<i64>) -> MemberEntitlement {
        MemberEntitlement {
            hub_user_id: id.to_owned(),
            ent_pro: pro,
            ent_trial_ends_at: trial,
        }
    }

    #[test]
    fn plan_updates_from_members() {
        let rows = vec![row("u1", "s1", None), row("u2", "s2", None)];
        let members = vec![member("s1", true, Some(5)), member("s2", false, None)];
        assert_eq!(
            plan_updates(&rows, &members),
            vec![
                RowUpdate::Refresh {
                    user_uuid: UserId::from("u1"),
                    ent_pro: true,
                    ent_trial_ends_at: Some(5)
                },
                RowUpdate::Refresh {
                    user_uuid: UserId::from("u2"),
                    ent_pro: false,
                    ent_trial_ends_at: None
                },
            ]
        );
    }

    #[test]
    fn missing_member_is_revoked() {
        let now = DateTime::from_timestamp(1_800_000_100, 0).unwrap().naive_utc();
        let rows = vec![row("u1", "s1", None), row("u2", "s2", Some(now))];
        let updates = plan_updates(&rows, &[member("other", true, None)]);
        assert_eq!(
            updates,
            vec![RowUpdate::Revoke {
                user_uuid: UserId::from("u1")
            }]
        );
        let mut revoked = row("u1", "s1", None);
        apply(&mut revoked, &updates[0], now);
        assert_eq!(revoked.revoked_at, Some(now));
    }

    #[test]
    fn error_keeps_values() {
        let rows = vec![row("u1", "s1", None)];
        assert_eq!(plan_from_response(500, b"{}", &rows).len(), 0);
        assert_eq!(plan_from_response(401, br#"{"members":[]}"#, &rows).len(), 0);
        assert_eq!(plan_from_response(200, b"not json", &rows).len(), 0);
        assert_eq!(plan_from_response(200, br#"{"members":[]}"#, &rows).len(), 0);
        let listed = br#"{"members":[{"hub_user_id":"other","ent_pro":true,"ent_trial_ends_at":null}]}"#;
        assert_eq!(plan_from_response(200, listed, &rows).len(), 1);
    }

    #[test]
    fn empty_member_list_keeps_values() {
        let rows = vec![row("u1", "s1", None), row("u2", "s2", None)];
        assert_eq!(plan_from_response(200, br#"{"members":[]}"#, &rows).len(), 0);
    }

    #[test]
    fn revoke_deletes_devices_before_marking() {
        let src = include_str!("refresh_job.rs");
        let start = src.find("async fn persist(").unwrap();
        let body = &src[start..];
        let delete = body.find("Device::delete_all_by_user(").unwrap();
        let mark = body.find("apply(row, update, now)").unwrap();
        let save = body.find("row.save(conn)").unwrap();
        assert!(delete < mark && mark < save);
    }

    #[test]
    fn request_url_has_no_key() {
        let url = request_url("https://hub.example.com/", "nas id/1");
        assert_eq!(url, "https://hub.example.com/api/family/nas/nas%20id%2F1/entitlements");
        assert!(!url.contains('?') && !url.contains('@') && !url.to_lowercase().contains("key"));
    }
}
