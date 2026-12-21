use std::{
    collections::HashMap,
    convert::Infallible,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};

use chrono::DateTime;
use futures::{Sink, SinkExt, StreamExt};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{Mutex, mpsc},
};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Bytes, Message,
        handshake::server::{ErrorResponse, Request as WsServerRequest, Response as WsServerResponse},
        http::header::AUTHORIZATION,
    },
};
use uuid::Uuid;
use webrtc::{
    data_channel::{DataChannel, DataChannelEvent},
    peer_connection::{
        PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCConfigurationBuilder,
        RTCIceCandidateInit, RTCPeerConnectionIceEvent, RTCSessionDescription,
    },
};

use crate::db::models::{HubUser, UserId};

use super::{
    chunking::{HubSignalingMessage, WebRtcChunkFrame, WebRtcRequest, WebRtcResponse, reassemble_frames},
    hub_ws::{
        INITIAL_BACKOFF, MAX_BACKOFF, PASSWORD_PRODUCT_ID, apply_revocation, build_ws_request, build_ws_url,
        handle_signaling_text, mask_email, next_backoff_delay, run_hub_ws_loop,
    },
    peer::{MAX_CONCURRENT_PEERS, TunnelPeerManager, parse_ice_candidate},
    proxy::TunnelProxy,
};

/// Request URI and `Authorization` header observed by the mock hub WebSocket server.
type CapturedRequest = Arc<Mutex<Option<(String, Option<String>)>>>;

struct OffererHandler {
    ice_tx: mpsc::UnboundedSender<serde_json::Value>,
}

#[rocket::async_trait]
impl PeerConnectionEventHandler for OffererHandler {
    async fn on_ice_candidate(&self, event: RTCPeerConnectionIceEvent) {
        if let Ok(init) = event.candidate.to_json()
            && let Ok(val) = serde_json::to_value(&init)
        {
            drop(self.ice_tx.send(val));
        }
    }
}

#[derive(Default)]
struct CaptureSink {
    sent: Vec<Message>,
}

impl Sink<Message> for CaptureSink {
    type Error = Infallible;

    fn poll_ready(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn start_send(mut self: Pin<&mut Self>, item: Message) -> Result<(), Self::Error> {
        self.sent.push(item);
        Ok(())
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }
}

async fn spawn_mock_http_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let large_body = serde_json::to_vec(&serde_json::json!({
        "blob": "a".repeat(20_000),
    }))
    .unwrap();

    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let large_body = large_body.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 2048];
                loop {
                    let Ok(n) = socket.read(&mut tmp).await else { return };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let head_str = String::from_utf8_lossy(&buf);
                let first_line = head_str.lines().next().unwrap_or("");
                let (status, body) = if first_line.starts_with("GET /api/config ") {
                    ("200 OK", br#"{"ok":true,"product":"password"}"#.to_vec())
                } else if first_line.starts_with("GET /api/large ") {
                    ("200 OK", large_body)
                } else {
                    ("404 Not Found", br#"{"error":"not_found"}"#.to_vec())
                };
                let reply = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                drop(socket.write_all(reply.as_bytes()).await);
                drop(socket.write_all(&body).await);
                drop(socket.shutdown().await);
            });
        }
    });
    port
}

async fn create_loopback_offerer() -> (Arc<dyn PeerConnection>, mpsc::UnboundedReceiver<serde_json::Value>) {
    let (ice_tx, ice_rx) = mpsc::unbounded_channel();
    let config = RTCConfigurationBuilder::default().with_ice_servers(vec![]).build();
    let pc: Arc<dyn PeerConnection> = Arc::new(
        PeerConnectionBuilder::new()
            .with_configuration(config)
            .with_handler(Arc::new(OffererHandler { ice_tx }))
            .with_udp_addrs(vec!["127.0.0.1:0"])
            .build()
            .await
            .unwrap(),
    );
    (pc, ice_rx)
}

async fn receive_tunnel_response(dc: &Arc<dyn DataChannel>) -> (WebRtcResponse, usize) {
    let mut frames = Vec::new();
    let mut expected_total: Option<usize> = None;

    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(event) = dc.poll().await {
            if let DataChannelEvent::OnMessage(msg) = event {
                let text = String::from_utf8(msg.data.to_vec()).unwrap();
                if let Ok(chunk) = serde_json::from_str::<WebRtcChunkFrame>(&text) {
                    expected_total = Some(chunk.total as usize);
                    frames.push(text);
                    if Some(frames.len()) == expected_total {
                        return (reassemble_frames(&frames).unwrap(), frames.len());
                    }
                } else {
                    let single = vec![text];
                    return (reassemble_frames(&single).unwrap(), 1);
                }
            }
        }
        panic!("data channel closed before full response was received");
    })
    .await
    .expect("timed out waiting for data-channel response")
}

async fn test_shutdown_handle() -> rocket::Shutdown {
    let mut cfg = rocket::Config::debug_default();
    cfg.log_level = rocket::config::LogLevel::Off;
    cfg.shutdown.ctrlc = false;
    #[cfg(unix)]
    cfg.shutdown.signals.clear();
    rocket::custom(cfg).ignite().await.unwrap().shutdown()
}

#[tokio::test]
async fn webrtc_data_channel_e2e_request_and_chunked_response() {
    let http_port = spawn_mock_http_server().await;
    let proxy = Arc::new(TunnelProxy::new(&format!("http://127.0.0.1:{http_port}")));
    let (sig_tx, mut sig_rx) = mpsc::channel(64);
    let peer_manager = Arc::new(
        TunnelPeerManager::new(proxy, sig_tx, vec![]).with_udp_addrs(vec!["127.0.0.1:0".to_owned()]),
    );

    let client_id = Uuid::new_v4();
    let (offerer_pc, mut offerer_ice_rx) = create_loopback_offerer().await;
    let dc = offerer_pc.create_data_channel("api", None).await.unwrap();

    let offer = offerer_pc.create_offer(None).await.unwrap();
    let offer_sdp = offer.sdp.clone();
    offerer_pc.set_local_description(offer).await.unwrap();

    let answer_sdp = peer_manager.handle_offer(client_id, offer_sdp).await.unwrap();
    let answer = RTCSessionDescription::answer(answer_sdp).unwrap();
    offerer_pc.set_remote_description(answer).await.unwrap();

    let ice_manager = Arc::clone(&peer_manager);
    let forward_to_answerer = tokio::spawn(async move {
        while let Some(cand) = offerer_ice_rx.recv().await {
            drop(ice_manager.handle_candidate(client_id, cand).await);
        }
    });

    let ice_offerer = Arc::clone(&offerer_pc);
    let forward_to_offerer = tokio::spawn(async move {
        while let Some(msg) = sig_rx.recv().await {
            if let HubSignalingMessage::Candidate { candidate, .. } = msg
                && let Ok(init) = serde_json::from_value::<RTCIceCandidateInit>(candidate)
            {
                drop(ice_offerer.add_ice_candidate(init).await);
            }
        }
    });

    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(event) = dc.poll().await {
            if matches!(event, DataChannelEvent::OnOpen) {
                return;
            }
        }
        panic!("data channel closed before opening");
    })
    .await
    .expect("timed out waiting for data channel OnOpen");

    let small_req = WebRtcRequest {
        id: "req-small".to_owned(),
        method: "GET".to_owned(),
        path: "/api/config".to_owned(),
        headers: HashMap::new(),
        body: None,
        raw_body: None,
        is_base64: None,
    };
    dc.send_text(&serde_json::to_string(&small_req).unwrap()).await.unwrap();
    let (small_resp, small_frames) = receive_tunnel_response(&dc).await;
    assert_eq!(small_frames, 1);
    assert_eq!(small_resp.id, "req-small");
    assert_eq!(small_resp.status, 200);
    assert_eq!(
        small_resp.body,
        Some(serde_json::json!({ "ok": true, "product": "password" }))
    );

    let large_req = WebRtcRequest {
        id: "req-large".to_owned(),
        method: "GET".to_owned(),
        path: "/api/large".to_owned(),
        headers: HashMap::new(),
        body: None,
        raw_body: None,
        is_base64: None,
    };
    dc.send_text(&serde_json::to_string(&large_req).unwrap()).await.unwrap();
    let (large_resp, large_frames) = receive_tunnel_response(&dc).await;
    assert!(large_frames >= 2, "expected chunked response, got {large_frames} frames");
    assert_eq!(large_resp.id, "req-large");
    assert_eq!(large_resp.status, 200);
    let blob = large_resp.body.unwrap()["blob"].as_str().unwrap().to_owned();
    assert_eq!(blob.len(), 20_000);

    forward_to_answerer.abort();
    forward_to_offerer.abort();
    peer_manager.close_all().await;
    drop(offerer_pc.close().await);
}

#[tokio::test]
async fn candidate_accepts_camel_and_snake_case_and_empty() {
    let camel = serde_json::json!({
        "candidate": "candidate:1 1 UDP 2122252543 192.168.1.2 50000 typ host",
        "sdpMid": "0",
        "sdpMLineIndex": 0,
        "usernameFragment": "ufrag-camel"
    });
    let parsed_camel = parse_ice_candidate(&camel).unwrap().unwrap();
    assert_eq!(parsed_camel.sdp_mid.as_deref(), Some("0"));
    assert_eq!(parsed_camel.sdp_mline_index, Some(0));
    assert_eq!(parsed_camel.username_fragment.as_deref(), Some("ufrag-camel"));

    let snake = serde_json::json!({
        "candidate": "candidate:2 1 UDP 2122252543 192.168.1.3 50001 typ host",
        "sdp_mid": "1",
        "sdp_mline_index": 2,
        "username_fragment": "ufrag-snake"
    });
    let parsed_snake = parse_ice_candidate(&snake).unwrap().unwrap();
    assert_eq!(parsed_snake.sdp_mid.as_deref(), Some("1"));
    assert_eq!(parsed_snake.sdp_mline_index, Some(2));
    assert_eq!(parsed_snake.username_fragment.as_deref(), Some("ufrag-snake"));

    assert_eq!(parse_ice_candidate(&serde_json::Value::Null).unwrap(), None);
    assert_eq!(
        parse_ice_candidate(&serde_json::json!({ "candidate": "", "sdpMid": "0", "sdpMLineIndex": 0 })).unwrap(),
        None
    );

    let (sig_tx, _sig_rx) = mpsc::channel(8);
    let proxy = Arc::new(TunnelProxy::new("http://127.0.0.1:9"));
    let pm = TunnelPeerManager::new(proxy, sig_tx, vec![]);
    assert_eq!(
        pm.handle_candidate(Uuid::new_v4(), serde_json::json!({ "candidate": "" }))
            .await,
        Ok(())
    );
}

#[tokio::test]
async fn hub_ws_handshake_signaling_and_ping_pong() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ws_port = listener.local_addr().unwrap().port();
    let captured_req: CapturedRequest = Arc::new(Mutex::new(None));
    let captured_in_server = Arc::clone(&captured_req);

    let server_task = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let ws = accept_hdr_async(
            stream,
            |req: &WsServerRequest, resp: WsServerResponse| -> Result<WsServerResponse, ErrorResponse> {
                let auth = req
                    .headers()
                    .get(AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned);
                let uri = format!("{}", req.uri());
                if let Ok(mut guard) = captured_in_server.try_lock() {
                    *guard = Some((uri, auth));
                }
                Ok(resp)
            },
        )
        .await
        .unwrap();
        let (mut write, mut read) = ws.split();

        write.send(Message::Ping(Bytes::from_static(b"ws-ping"))).await.unwrap();
        let pong_frame = tokio::time::timeout(Duration::from_secs(5), read.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(pong_frame, Message::Pong(Bytes::from_static(b"ws-ping")));

        write.send(Message::text(r#"{"type":"ping"}"#)).await.unwrap();
        let json_pong = tokio::time::timeout(Duration::from_secs(5), read.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let Message::Text(pong_text) = json_pong else {
            panic!("expected text pong frame");
        };
        let parsed: HubSignalingMessage = serde_json::from_str(pong_text.as_str()).unwrap();
        assert_eq!(parsed, HubSignalingMessage::Pong);
    });

    let proxy = Arc::new(TunnelProxy::new("http://127.0.0.1:9"));
    let (sig_tx, sig_rx) = mpsc::channel(16);
    let peer_manager = Arc::new(
        TunnelPeerManager::new(proxy, sig_tx, vec![]).with_udp_addrs(vec!["127.0.0.1:0".to_owned()]),
    );
    let shutdown = test_shutdown_handle().await;
    let shutdown_trigger = shutdown.clone();

    let loop_task = tokio::spawn(run_hub_ws_loop(
        format!("ws://127.0.0.1:{ws_port}/ws/tunnel"),
        "secret-hub-key".to_owned(),
        Arc::clone(&peer_manager),
        sig_rx,
        shutdown,
        None,
    ));

    server_task.await.unwrap();
    let (uri, auth) = captured_req.lock().await.clone().unwrap();
    assert_eq!(uri, format!("/ws/tunnel?product={PASSWORD_PRODUCT_ID}"));
    assert_eq!(auth.as_deref(), Some("Bearer secret-hub-key"));

    let (offerer_pc, _ice_rx) = create_loopback_offerer().await;
    drop(offerer_pc.create_data_channel("requests", None).await.unwrap());
    let offer = offerer_pc.create_offer(None).await.unwrap();
    let client_id = Uuid::new_v4();
    let mut sink = CaptureSink::default();

    let offer_msg = serde_json::to_string(&HubSignalingMessage::Offer {
        client_id: Some(client_id),
        sdp: offer.sdp,
        is_guest_share: false,
        share_token: None,
    })
    .unwrap();
    handle_signaling_text(&offer_msg, &peer_manager, &mut sink, None).await;
    assert_eq!(peer_manager.active_peer_count().await, 1);
    assert_eq!(sink.sent.len(), 1);
    let Message::Text(ans_text) = &sink.sent[0] else {
        panic!("expected Answer text message");
    };
    assert!(matches!(
        serde_json::from_str::<HubSignalingMessage>(ans_text.as_str()).unwrap(),
        HubSignalingMessage::Answer { client_id: Some(cid), .. } if cid == client_id
    ));

    let cand_msg = serde_json::to_string(&HubSignalingMessage::Candidate {
        client_id: Some(client_id),
        candidate: serde_json::json!({ "candidate": "" }),
    })
    .unwrap();
    handle_signaling_text(&cand_msg, &peer_manager, &mut sink, None).await;

    let disc_msg = serde_json::to_string(&HubSignalingMessage::ClientDisconnected { client_id }).unwrap();
    handle_signaling_text(&disc_msg, &peer_manager, &mut sink, None).await;
    assert_eq!(peer_manager.active_peer_count().await, 0);

    drop(offerer_pc.close().await);
    shutdown_trigger.notify();
    tokio::time::timeout(Duration::from_secs(5), loop_task).await.unwrap().unwrap();
}

#[test]
fn backoff_doubles_from_2s_to_30s_cap() {
    assert_eq!(INITIAL_BACKOFF, Duration::from_secs(2));
    assert_eq!(MAX_BACKOFF, Duration::from_secs(30));
    assert_eq!(next_backoff_delay(Duration::ZERO), Duration::from_secs(2));
    assert_eq!(next_backoff_delay(Duration::from_secs(2)), Duration::from_secs(4));
    assert_eq!(next_backoff_delay(Duration::from_secs(4)), Duration::from_secs(8));
    assert_eq!(next_backoff_delay(Duration::from_secs(8)), Duration::from_secs(16));
    assert_eq!(next_backoff_delay(Duration::from_secs(16)), Duration::from_secs(30));
    assert_eq!(next_backoff_delay(Duration::from_secs(30)), Duration::from_secs(30));
}

#[tokio::test]
async fn revoke_member_masks_email_and_plans_revocation() {
    let masked = mask_email("alice.smith@example.com");
    assert_eq!(masked, "a***@example.com");
    assert!(!masked.contains("alice"));
    assert_eq!(mask_email("x@y.com"), "x***@y.com");
    assert_eq!(mask_email("@example.com"), "***@example.com");
    assert_eq!(mask_email("localonly"), "l***");
    assert_eq!(mask_email(""), "***");

    let created = DateTime::from_timestamp(1_800_000_000, 0).unwrap().naive_utc();
    let revoked = DateTime::from_timestamp(1_800_000_500, 0).unwrap().naive_utc();
    let mut row = HubUser {
        user_uuid: UserId::from("user-1"),
        hub_sub: "hub-sub-1".to_owned(),
        hub_role: "member".to_owned(),
        ent_pro: true,
        ent_trial_ends_at: None,
        ent_refreshed_at: created,
        revoked_at: None,
        created_at: created,
    };
    apply_revocation(&mut row, revoked);
    assert_eq!(row.revoked_at, Some(revoked));

    let src = include_str!("hub_ws.rs");
    let fn_start = src.find("pub async fn revoke_hub_member(").unwrap();
    let fn_body = &src[fn_start..];
    let delete_pos = fn_body.find("Device::delete_all_by_user(").unwrap();
    let mark_pos = fn_body.find("apply_revocation(").unwrap();
    let save_pos = fn_body.find("row.save(").unwrap();
    assert!(delete_pos < mark_pos && mark_pos < save_pos);

    let (sig_tx, _sig_rx) = mpsc::channel(4);
    let proxy = Arc::new(TunnelProxy::new("http://127.0.0.1:9"));
    let pm = Arc::new(TunnelPeerManager::new(proxy, sig_tx, vec![]));
    let mut sink = CaptureSink::default();
    let revoke_msg = serde_json::to_string(&HubSignalingMessage::RevokeMember {
        user_id: Some("hub-sub-1".to_owned()),
        email: "alice@example.com".to_owned(),
    })
    .unwrap();
    handle_signaling_text(&revoke_msg, &pm, &mut sink, None).await;
    assert_eq!(sink.sent.len(), 0);
}

#[tokio::test]
async fn guest_offer_and_missing_client_id_are_dropped_silently() {
    let (sig_tx, _sig_rx) = mpsc::channel(8);
    let proxy = Arc::new(TunnelProxy::new("http://127.0.0.1:9"));
    let peer_manager = Arc::new(TunnelPeerManager::new(proxy, sig_tx, vec![]));
    let mut sink = CaptureSink::default();

    let guest_flag_offer = serde_json::to_string(&HubSignalingMessage::Offer {
        client_id: Some(Uuid::new_v4()),
        sdp: "v=0\r\n".to_owned(),
        is_guest_share: true,
        share_token: None,
    })
    .unwrap();
    handle_signaling_text(&guest_flag_offer, &peer_manager, &mut sink, None).await;

    let share_token_offer = serde_json::to_string(&HubSignalingMessage::Offer {
        client_id: Some(Uuid::new_v4()),
        sdp: "v=0\r\n".to_owned(),
        is_guest_share: false,
        share_token: Some("guest-share-secret".to_owned()),
    })
    .unwrap();
    handle_signaling_text(&share_token_offer, &peer_manager, &mut sink, None).await;

    let missing_client_offer = serde_json::to_string(&HubSignalingMessage::Offer {
        client_id: None,
        sdp: "v=0\r\n".to_owned(),
        is_guest_share: false,
        share_token: None,
    })
    .unwrap();
    handle_signaling_text(&missing_client_offer, &peer_manager, &mut sink, None).await;

    assert_eq!(peer_manager.active_peer_count().await, 0);
    assert_eq!(sink.sent.len(), 0);
}

#[test]
fn ws_request_puts_bearer_in_header_never_in_url() {
    assert_eq!(
        build_ws_url("wss://hub.nomidocloud.com/ws/tunnel"),
        "wss://hub.nomidocloud.com/ws/tunnel?product=password"
    );
    assert_eq!(
        build_ws_url("wss://hub.nomidocloud.com/ws/tunnel?region=eu"),
        "wss://hub.nomidocloud.com/ws/tunnel?region=eu&product=password"
    );

    let req = build_ws_request("wss://hub.nomidocloud.com/ws/tunnel", "  top-secret-api-key  ").unwrap();
    let uri_str = format!("{}", req.uri());
    assert_eq!(uri_str, "wss://hub.nomidocloud.com/ws/tunnel?product=password");
    assert!(!uri_str.contains("top-secret-api-key"));
    assert!(!uri_str.contains("api_key"));
    assert_eq!(
        req.headers().get(AUTHORIZATION).and_then(|v| v.to_str().ok()),
        Some("Bearer top-secret-api-key")
    );

    assert!(build_ws_request("wss://hub.nomidocloud.com/ws/tunnel", "   ").is_err());
}

#[tokio::test]
async fn peer_manager_enforces_max_concurrent_peers() {
    assert_eq!(MAX_CONCURRENT_PEERS, 64);

    let (sig_tx, _sig_rx) = mpsc::channel(16);
    let proxy = Arc::new(TunnelProxy::new("http://127.0.0.1:9"));
    let peer_manager = TunnelPeerManager::new(proxy, sig_tx, vec![])
        .with_max_peers(2)
        .with_udp_addrs(vec!["127.0.0.1:0".to_owned()]);

    let (offerer_pc, _ice_rx) = create_loopback_offerer().await;
    drop(offerer_pc.create_data_channel("api", None).await.unwrap());
    let offer_sdp = offerer_pc.create_offer(None).await.unwrap().sdp;

    let c1 = Uuid::new_v4();
    let c2 = Uuid::new_v4();
    let c3 = Uuid::new_v4();

    assert!(peer_manager.handle_offer(c1, offer_sdp.clone()).await.is_ok());
    assert!(peer_manager.handle_offer(c2, offer_sdp.clone()).await.is_ok());
    assert_eq!(peer_manager.active_peer_count().await, 2);

    assert_eq!(
        peer_manager.handle_offer(c3, offer_sdp.clone()).await,
        Err("MAX_PEERS_REACHED".to_owned())
    );
    assert_eq!(peer_manager.active_peer_count().await, 2);

    // Reconnecting an existing client replaces its peer without exceeding the cap.
    assert!(peer_manager.handle_offer(c1, offer_sdp.clone()).await.is_ok());
    assert_eq!(peer_manager.active_peer_count().await, 2);

    peer_manager.handle_client_disconnected(c2).await;
    assert_eq!(peer_manager.active_peer_count().await, 1);
    assert!(peer_manager.handle_offer(c3, offer_sdp).await.is_ok());
    assert_eq!(peer_manager.active_peer_count().await, 2);

    peer_manager.close_all().await;
    assert_eq!(peer_manager.active_peer_count().await, 0);
    drop(offerer_pc.close().await);
}
