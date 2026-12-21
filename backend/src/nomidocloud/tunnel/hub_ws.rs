//! Hub signaling WebSocket client, exponential-backoff reconnect loop,
//! signaling router, and member-revocation handler for the Nomidocloud tunnel.

use std::{fmt::Display, sync::Arc, time::Duration};

use chrono::{NaiveDateTime, Utc};
use futures::{Sink, SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{
        Message,
        client::IntoClientRequest,
        handshake::client::Request,
        http::{HeaderValue, header::AUTHORIZATION},
    },
};

use crate::db::{
    DbPool,
    models::{Device, HubUser, User},
};

use super::{chunking::HubSignalingMessage, peer::TunnelPeerManager};

pub const PASSWORD_PRODUCT_ID: &str = "password";
pub const INITIAL_BACKOFF: Duration = Duration::from_secs(2);
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// Masks an email address before logging so full PII never reaches NAS logs.
#[must_use]
pub fn mask_email(email: &str) -> String {
    let trimmed = email.trim();
    if let Some((local, domain)) = trimmed.split_once('@') {
        match local.chars().next() {
            Some(first) => format!("{first}***@{domain}"),
            None => format!("***@{domain}"),
        }
    } else {
        match trimmed.chars().next() {
            Some(first) => format!("{first}***"),
            None => "***".to_owned(),
        }
    }
}

/// Computes the next reconnect delay, doubling from 2 s up to a 30 s cap.
#[must_use]
pub fn next_backoff_delay(current: Duration) -> Duration {
    if current < INITIAL_BACKOFF {
        INITIAL_BACKOFF
    } else {
        current.saturating_mul(2).min(MAX_BACKOFF)
    }
}

/// Appends `product=password` to the hub WebSocket URL without ever embedding `api_key`.
#[must_use]
pub fn build_ws_url(base_ws_url: &str) -> String {
    let trimmed = base_ws_url.trim();
    if trimmed.contains('?') {
        format!("{trimmed}&product={PASSWORD_PRODUCT_ID}")
    } else {
        format!("{trimmed}?product={PASSWORD_PRODUCT_ID}")
    }
}

/// Builds the WebSocket upgrade request placing `api_key` strictly in `Authorization: Bearer`.
pub fn build_ws_request(base_ws_url: &str, api_key: &str) -> Result<Request, String> {
    let trimmed_key = api_key.trim();
    if trimmed_key.is_empty() {
        return Err("HUB_API_KEY is empty".to_owned());
    }
    let url = build_ws_url(base_ws_url);
    let mut request = url
        .into_client_request()
        .map_err(|err| format!("invalid hub WebSocket URL: {err}"))?;
    let auth_value = HeaderValue::from_str(&format!("Bearer {trimmed_key}"))
        .map_err(|err| format!("invalid HUB_API_KEY header value: {err}"))?;
    request.headers_mut().insert(AUTHORIZATION, auth_value);
    Ok(request)
}

pub(crate) fn apply_revocation(row: &mut HubUser, now: NaiveDateTime) {
    row.revoked_at = Some(now);
}

/// Revokes a hub member locally by deleting all their devices first and only
/// then setting `revoked_at` on the `hub_users` row.
pub async fn revoke_hub_member(pool: &DbPool, user_id: Option<&str>, email: &str) {
    let masked = mask_email(email);
    let Ok(conn) = pool.get().await else {
        error!("Failed to get DB connection while revoking hub member {masked}");
        return;
    };

    let mut row = match user_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sub) => HubUser::find_by_sub(sub, &conn).await.map(|(_, row)| row),
        None => None,
    };

    if row.is_none() {
        let trimmed_email = email.trim();
        if !trimmed_email.is_empty()
            && let Some(user) = User::find_by_mail(trimmed_email, &conn).await
        {
            row = HubUser::find_by_user(&user.uuid, &conn).await;
        }
    }

    let Some(mut row) = row else {
        warn!("Ignoring revoke_member for {masked}: no linked hub_users row found");
        return;
    };

    if row.revoked_at.is_some() {
        info!("Hub member {masked} is already revoked");
        return;
    }

    if Device::delete_all_by_user(&row.user_uuid, &conn).await.is_err() {
        error!("Failed to delete devices for revoked hub member {masked}; leaving row active");
        return;
    }

    apply_revocation(&mut row, Utc::now().naive_utc());
    if row.save(&conn).await.is_err() {
        error!("Failed to persist revocation for hub member {masked}");
    } else {
        info!("Revoked hub member {masked} and deleted associated devices");
    }
}

pub async fn handle_signaling_text<S>(
    text: &str,
    peer_manager: &Arc<TunnelPeerManager>,
    ws_write: &mut S,
    pool: Option<&DbPool>,
) where
    S: Sink<Message> + Unpin,
    S::Error: Display,
{
    let msg: HubSignalingMessage = match serde_json::from_str(text) {
        Ok(msg) => msg,
        Err(err) => {
            warn!("Ignoring malformed hub signaling message: {err}");
            return;
        }
    };

    match msg {
        HubSignalingMessage::Registered { username, product } => {
            info!("Hub tunnel registered as '{username}' (product: {product:?})");
        }
        HubSignalingMessage::Connected {
            username,
            client_id,
            target,
            product,
        } => {
            info!("Hub tunnel connected (username: {username:?}, client_id: {client_id:?}, target: {target:?}, product: {product:?})");
        }
        HubSignalingMessage::ClientConnected { client_id } => {
            debug!("Hub tunnel client connected: {client_id}");
        }
        HubSignalingMessage::ClientDisconnected { client_id } => {
            peer_manager.handle_client_disconnected(client_id).await;
        }
        HubSignalingMessage::NasDisconnected => {
            warn!("Hub reported NAS disconnected; closing active WebRTC peers");
            peer_manager.close_all().await;
        }
        HubSignalingMessage::Offer {
            client_id,
            sdp,
            is_guest_share,
            share_token,
        } => {
            if is_guest_share || share_token.is_some() {
                warn!("Dropping unauthorized guest share offer for product={PASSWORD_PRODUCT_ID}");
                return;
            }
            let Some(cid) = client_id else {
                warn!("Dropping WebRTC offer missing client_id");
                return;
            };
            match peer_manager.handle_offer(cid, sdp).await {
                Ok(answer_sdp) => {
                    let answer = HubSignalingMessage::Answer {
                        client_id: Some(cid),
                        sdp: answer_sdp,
                    };
                    send_signaling_message(ws_write, &answer).await;
                }
                Err(err) => warn!("Failed handling WebRTC offer for {cid}: {err}"),
            }
        }
        HubSignalingMessage::Candidate { client_id, candidate } => {
            let Some(cid) = client_id else {
                warn!("Dropping ICE candidate missing client_id");
                return;
            };
            if let Err(err) = peer_manager.handle_candidate(cid, candidate).await {
                warn!("Failed applying remote ICE candidate for {cid}: {err}");
            }
        }
        HubSignalingMessage::Ping => {
            send_signaling_message(ws_write, &HubSignalingMessage::Pong).await;
        }
        HubSignalingMessage::Pong => {
            debug!("Received signaling pong from hub");
        }
        HubSignalingMessage::Error { message } => {
            warn!("Hub signaling error: {message}");
        }
        HubSignalingMessage::SessionRevoked { message } => {
            warn!("Hub tunnel session revoked: {message}");
            peer_manager.close_all().await;
        }
        HubSignalingMessage::RevokeMember { user_id, email } => {
            info!("Received revoke_member from hub for {}", mask_email(&email));
            if let Some(pool) = pool {
                revoke_hub_member(pool, user_id.as_deref(), &email).await;
            } else {
                warn!("Skipping revoke_member for {}: no DB pool provided", mask_email(&email));
            }
        }
        HubSignalingMessage::Answer { .. } => {
            debug!("Ignoring unexpected signaling answer from hub");
        }
    }
}

async fn send_signaling_message<S>(ws_write: &mut S, msg: &HubSignalingMessage)
where
    S: Sink<Message> + Unpin,
    S::Error: Display,
{
    match serde_json::to_string(msg) {
        Ok(json) => {
            if let Err(err) = ws_write.send(Message::text(json)).await {
                warn!("Failed sending hub signaling message: {err}");
            }
        }
        Err(err) => warn!("Failed serializing hub signaling message: {err}"),
    }
}

pub async fn run_hub_ws_loop(
    hub_ws_url: String,
    api_key: String,
    peer_manager: Arc<TunnelPeerManager>,
    mut outgoing_rx: mpsc::Receiver<HubSignalingMessage>,
    mut shutdown: rocket::Shutdown,
    pool: Option<DbPool>,
) {
    let mut backoff = INITIAL_BACKOFF;

    loop {
        let request = match build_ws_request(&hub_ws_url, &api_key) {
            Ok(req) => req,
            Err(err) => {
                error!("Stopping hub WebSocket tunnel: {err}");
                peer_manager.close_all().await;
                return;
            }
        };

        let connect_result = tokio::select! {
            () = &mut shutdown => {
                info!("Hub tunnel shutting down before connect");
                peer_manager.close_all().await;
                return;
            }
            res = connect_async(request) => res,
        };

        let (ws_stream, _) = match connect_result {
            Ok(pair) => {
                info!("Connected to Nomidocloud hub signaling WebSocket");
                backoff = INITIAL_BACKOFF;
                pair
            }
            Err(err) => {
                warn!(
                    "Hub signaling WebSocket connection failed: {err}; reconnecting in {}s",
                    backoff.as_secs()
                );
                if wait_backoff_or_shutdown(backoff, &mut shutdown).await {
                    peer_manager.close_all().await;
                    return;
                }
                backoff = next_backoff_delay(backoff);
                continue;
            }
        };

        let (mut ws_write, mut ws_read) = ws_stream.split();

        let should_exit = loop {
            tokio::select! {
                () = &mut shutdown => {
                    info!("Hub tunnel shutting down");
                    drop(ws_write.send(Message::Close(None)).await);
                    break true;
                }
                maybe_out = outgoing_rx.recv() => {
                    let Some(msg) = maybe_out else {
                        info!("Hub tunnel outgoing signaling channel closed");
                        break true;
                    };
                    send_signaling_message(&mut ws_write, &msg).await;
                }
                maybe_in = ws_read.next() => {
                    match maybe_in {
                        Some(Ok(Message::Text(text))) => {
                            handle_signaling_text(text.as_str(), &peer_manager, &mut ws_write, pool.as_ref()).await;
                        }
                        Some(Ok(Message::Ping(payload))) => {
                            if let Err(err) = ws_write.send(Message::Pong(payload)).await {
                                warn!("Failed sending WebSocket pong: {err}");
                                break false;
                            }
                        }
                        Some(Ok(Message::Close(_))) => {
                            info!("Hub signaling WebSocket closed by remote");
                            break false;
                        }
                        Some(Ok(Message::Pong(_) | Message::Frame(_))) => {}
                        Some(Ok(Message::Binary(_))) => {
                            debug!("Ignoring unexpected binary WebSocket frame from hub");
                        }
                        Some(Err(err)) => {
                            warn!("Hub signaling WebSocket read error: {err}");
                            break false;
                        }
                        None => {
                            info!("Hub signaling WebSocket stream ended");
                            break false;
                        }
                    }
                }
            }
        };

        if should_exit {
            peer_manager.close_all().await;
            return;
        }

        if wait_backoff_or_shutdown(backoff, &mut shutdown).await {
            peer_manager.close_all().await;
            return;
        }
        backoff = next_backoff_delay(backoff);
    }
}

async fn wait_backoff_or_shutdown(delay: Duration, shutdown: &mut rocket::Shutdown) -> bool {
    tokio::select! {
        () = shutdown => true,
        () = tokio::time::sleep(delay) => false,
    }
}
