use chrono::NaiveDateTime;
use diesel::prelude::*;

use crate::{
    api::EmptyResult,
    db::{
        DbConn,
        models::{User, UserId},
        schema::{hub_users, users},
    },
    error::MapResult,
};

#[derive(Identifiable, Queryable, Insertable, AsChangeset, Selectable, Clone, Debug)]
#[diesel(table_name = hub_users)]
#[diesel(primary_key(user_uuid))]
pub struct HubUser {
    pub user_uuid: UserId,
    pub hub_sub: String,
    pub hub_role: String,
    pub ent_pro: bool,
    pub ent_trial_ends_at: Option<NaiveDateTime>,
    pub ent_refreshed_at: NaiveDateTime,
    pub revoked_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
}

impl HubUser {
    pub async fn save(&self, conn: &DbConn) -> EmptyResult {
        db_run! { conn:
            mysql {
                diesel::replace_into(hub_users::table)
                    .values(self)
                    .execute(conn)
                    .map_res("Error saving hub user")
            }
            postgresql, sqlite {
                diesel::insert_into(hub_users::table)
                    .values(self)
                    .on_conflict(hub_users::user_uuid)
                    .do_update()
                    .set(self)
                    .execute(conn)
                    .map_res("Error saving hub user")
            }
        }
    }

    pub async fn find_by_user(user_uuid: &UserId, conn: &DbConn) -> Option<Self> {
        conn.run(move |conn| {
            hub_users::table
                .filter(hub_users::user_uuid.eq(user_uuid))
                .first::<Self>(conn)
                .ok()
        })
        .await
    }

    pub async fn find_by_sub(hub_sub: &str, conn: &DbConn) -> Option<(User, Self)> {
        conn.run(move |conn| {
            users::table
                .inner_join(hub_users::table)
                .select(<(User, Self)>::as_select())
                .filter(hub_users::hub_sub.eq(hub_sub))
                .first::<(User, Self)>(conn)
                .ok()
        })
        .await
    }

    pub async fn find_all_active(conn: &DbConn) -> Vec<Self> {
        conn.run(move |conn| {
            hub_users::table
                .filter(hub_users::revoked_at.is_null())
                .load::<Self>(conn)
                .unwrap_or_default()
        })
        .await
    }

    pub async fn delete_by_user(user_uuid: &UserId, conn: &DbConn) -> EmptyResult {
        conn.run(move |conn| {
            diesel::delete(hub_users::table.filter(hub_users::user_uuid.eq(user_uuid)))
                .execute(conn)
                .map_res("Error deleting hub user")
        })
        .await
    }
}
