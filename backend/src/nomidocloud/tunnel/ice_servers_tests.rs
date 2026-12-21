use std::{
    collections::VecDeque,
    fmt::Write as _,
    sync::{Arc, Mutex as StdMutex},
    time::Duration,
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::mpsc,
};
use uuid::Uuid;
use webrtc::peer_connection::{
    PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCConfigurationBuilder, RTCSessionDescription,
};

use super::{
    ice_servers::{
        FALLBACK_STUN_PORT, HubIceServerProvider, ICE_SERVERS_PATH, IceServerConfig, IceServersResponse,
        MAX_RESPONSE_BYTES, MAX_TTL_SECONDS, MIN_TTL_SECONDS, REFRESH_MARGIN_SECONDS, fallback_ice_servers,
        filter_for_nas, hub_http_base_and_host, validate_response,
    },
    peer::TunnelPeerManager,
    proxy::TunnelProxy,
};

type CapturedRequests = Vec<(String, String, Option<String>)>;

#[derive(Clone)]
enum FakeResponse {
    Http { status: &'static str, extra: Vec<(&'static str, String)>, body: Vec<u8> },
    NoContentLength { status: &'static str, body: Vec<u8> },
    Delayed { delay: Duration, status: &'static str, body: Vec<u8> },
}

impl FakeResponse {
    fn json_ok(body: &serde_json::Value) -> Self {
        Self::Http {
            status: "200 OK",
            extra: vec![("Content-Type", "application/json".to_owned())],
            body: serde_json::to_vec(body).unwrap(),
        }
    }

    fn status(status: &'static str, body: &[u8]) -> Self {
        Self::Http { status, extra: Vec::new(), body: body.to_vec() }
    }
}

struct FakeHubServer {
    base_url: String,
    requests: Arc<StdMutex<CapturedRequests>>,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for FakeHubServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

impl FakeHubServer {
    async fn start(initial: Vec<FakeResponse>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        let responses = Arc::new(StdMutex::new(VecDeque::from(initial)));
        let req_ref = Arc::clone(&requests);

        let handle = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let req_ref = Arc::clone(&req_ref);
                let resp_ref = Arc::clone(&responses);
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

                    let head = String::from_utf8_lossy(&buf);
                    let mut lines = head.split("\r\n");
                    let mut parts = lines.next().unwrap_or("").split_whitespace();
                    let method = parts.next().unwrap_or("").to_owned();
                    let target = parts.next().unwrap_or("").to_owned();
                    let authorization = lines.find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.trim().eq_ignore_ascii_case("authorization").then(|| value.trim().to_owned())
                    });
                    req_ref.lock().unwrap().push((method, target, authorization));

                    let next = resp_ref
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or_else(|| FakeResponse::status("500 Internal Server Error", b"queue empty"));
                    let (status, extra, body, send_content_length) = match next {
                        FakeResponse::Http { status, extra, body } => (status, extra, body, true),
                        FakeResponse::NoContentLength { status, body } => (status, Vec::new(), body, false),
                        FakeResponse::Delayed { delay, status, body } => {
                            tokio::time::sleep(delay).await;
                            (status, Vec::new(), body, true)
                        }
                    };

                    let mut reply = format!("HTTP/1.1 {status}\r\n");
                    if send_content_length {
                        write!(reply, "Content-Length: {}\r\n", body.len()).unwrap();
                    }
                    reply.push_str("Connection: close\r\n");
                    for (name, value) in extra {
                        write!(reply, "{name}: {value}\r\n").unwrap();
                    }
                    reply.push_str("\r\n");
                    drop(socket.write_all(reply.as_bytes()).await);
                    drop(socket.write_all(&body).await);
                    drop(socket.shutdown().await);
                });
            }
        });

        Self { base_url: format!("http://127.0.0.1:{port}"), requests, handle }
    }

    fn request_count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }

    fn captured_requests(&self) -> Vec<(String, String, Option<String>)> {
        self.requests.lock().unwrap().clone()
    }
}

fn cfg(urls: &[&str], username: Option<&str>, credential: Option<&str>) -> IceServerConfig {
    IceServerConfig {
        urls: urls.iter().map(|s| (*s).to_owned()).collect(),
        username: username.map(ToOwned::to_owned),
        credential: credential.map(ToOwned::to_owned),
    }
}

fn sample_k1_payload(ttl_seconds: u64) -> serde_json::Value {
    serde_json::json!({
        "ice_servers": [
            { "urls": ["stun:turn.nomidocloud.com:3478"] },
            {
                "urls": [
                    "turn:turn.nomidocloud.com:3478?transport=udp",
                    "turn:turn.nomidocloud.com:3478?transport=tcp",
                    "turns:turn.nomidocloud.com:5349?transport=tcp"
                ],
                "username": "1700000000:abc",
                "credential": "SECRETCRED"
            }
        ],
        "ttl_seconds": ttl_seconds
    })
}

struct NoopPeerHandler;

#[rocket::async_trait]
impl PeerConnectionEventHandler for NoopPeerHandler {}

struct TestLogCapturer {
    records: StdMutex<Vec<String>>,
}

impl TestLogCapturer {
    const fn new() -> Self {
        Self { records: StdMutex::new(Vec::new()) }
    }
}

impl log::Log for TestLogCapturer {
    fn enabled(&self, _metadata: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        if let Ok(mut guard) = self.records.lock() {
            guard.push(format!("[{}] {}", record.level(), record.args()));
        }
    }

    fn flush(&self) {}
}

static LOG_CAPTURER: TestLogCapturer = TestLogCapturer::new();

#[tokio::test]
async fn fetches_with_bearer_and_passes_to_peer_manager() {
    let hub = FakeHubServer::start(vec![FakeResponse::json_ok(&sample_k1_payload(3600))]).await;
    let provider = Arc::new(HubIceServerProvider::new(&hub.base_url, "  hub-key-123  ".to_owned()).unwrap());
    let (sig_tx, _sig_rx) = mpsc::channel(8);
    let proxy = Arc::new(TunnelProxy::new("http://127.0.0.1:9"));
    let peer_manager = TunnelPeerManager::new(proxy, sig_tx, Vec::new()).with_ice_provider(Arc::clone(&provider));

    assert_eq!(
        peer_manager.current_ice_servers().await,
        vec![
            cfg(&["stun:turn.nomidocloud.com:3478"], None, None),
            cfg(&["turn:turn.nomidocloud.com:3478?transport=udp"], Some("1700000000:abc"), Some("SECRETCRED")),
        ]
    );

    let captured = hub.captured_requests();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].0, "GET");
    assert_eq!(captured[0].1, ICE_SERVERS_PATH);
    assert!(!captured[0].1.contains('?'));
    assert_eq!(captured[0].2.as_deref(), Some("Bearer hub-key-123"));
}

#[tokio::test]
async fn filter_for_nas_keeps_stun_and_udp_turn_only() {
    let filtered = filter_for_nas(vec![
        cfg(&["stun:stun.example.com:3478"], None, None),
        cfg(
            &[
                "turn:turn.example.com:3478?transport=UDP",
                "turn:turn.example.com:3478",
                "turn:turn.example.com:3478?transport=tcp",
                "turns:turn.example.com:5349?transport=tcp",
            ],
            Some("u"),
            Some("c"),
        ),
        cfg(
            &["turn:tcp-only.example.com:3478?transport=tcp", "turns:tls-only.example.com:5349?transport=tcp"],
            Some("u"),
            Some("c"),
        ),
    ]);

    assert_eq!(
        filtered,
        vec![
            cfg(&["stun:stun.example.com:3478"], None, None),
            cfg(&["turn:turn.example.com:3478?transport=UDP", "turn:turn.example.com:3478"], Some("u"), Some("c")),
        ]
    );

    let tcp_only = serde_json::json!({
        "ice_servers": [{
            "urls": ["turn:turn.example.com:3478?transport=tcp", "turns:turn.example.com:5349?transport=tcp"],
            "username": "u",
            "credential": "c"
        }],
        "ttl_seconds": 3600
    });
    let hub = FakeHubServer::start(vec![FakeResponse::json_ok(&tcp_only)]).await;
    let provider = HubIceServerProvider::new(&hub.base_url, "k".to_owned()).unwrap();
    assert_eq!(provider.ice_servers().await, fallback_ice_servers("127.0.0.1"));
}

#[tokio::test]
async fn cache_hits_until_margin_and_refetches_under_600s() {
    const NOW: i64 = 1_700_000_000;
    assert_eq!(REFRESH_MARGIN_SECONDS, 600);
    let first = serde_json::json!({ "ice_servers": [{ "urls": ["stun:first.example.com:3478"] }], "ttl_seconds": 3600 });
    let second = serde_json::json!({ "ice_servers": [{ "urls": ["stun:second.example.com:3478"] }], "ttl_seconds": 3600 });
    let hub = FakeHubServer::start(vec![FakeResponse::json_ok(&first), FakeResponse::json_ok(&second)]).await;
    let provider = HubIceServerProvider::new(&hub.base_url, "cache-key".to_owned()).unwrap();

    let s1 = provider.ice_servers_at(NOW).await;
    assert_eq!(s1[0].urls, vec!["stun:first.example.com:3478"]);
    assert_eq!(hub.request_count(), 1);

    assert_eq!(provider.ice_servers_at(NOW + 100).await, s1);
    assert_eq!(provider.ice_servers_at(NOW + 3000).await, s1);
    assert_eq!(hub.request_count(), 1);

    let s4 = provider.ice_servers_at(NOW + 3001).await;
    assert_eq!(s4[0].urls, vec!["stun:second.example.com:3478"]);
    assert_eq!(hub.request_count(), 2);
}

#[tokio::test]
async fn falls_back_to_hub_stun_on_http_redirect_network_and_timeout() {
    let expected_fallback = fallback_ice_servers("127.0.0.1");
    assert_eq!(expected_fallback[0].urls, vec![format!("stun:127.0.0.1:{FALLBACK_STUN_PORT}")]);

    let hub = FakeHubServer::start(vec![
        FakeResponse::status("401 Unauthorized", b"nope"),
        FakeResponse::status("403 Forbidden", b"nope"),
        FakeResponse::status("429 Too Many Requests", b"slow"),
        FakeResponse::status("500 Internal Server Error", b"err"),
        FakeResponse::Http {
            status: "302 Found",
            extra: vec![("Location", "http://127.0.0.1:9/redirect".to_owned())],
            body: Vec::new(),
        },
        FakeResponse::status("200 OK", &vec![b' '; MAX_RESPONSE_BYTES + 1]),
        FakeResponse::NoContentLength { status: "200 OK", body: vec![b' '; MAX_RESPONSE_BYTES + 1] },
        FakeResponse::json_ok(&sample_k1_payload(3600)),
    ])
    .await;

    let provider = HubIceServerProvider::new(&hub.base_url, "k".to_owned()).unwrap();
    for _ in 0..7 {
        assert_eq!(provider.ice_servers().await, expected_fallback);
    }
    assert_eq!(provider.ice_servers().await[0].urls, vec!["stun:turn.nomidocloud.com:3478"]);
    assert_eq!(hub.request_count(), 8);

    let slow_hub = FakeHubServer::start(vec![
        FakeResponse::Delayed {
            delay: Duration::from_millis(400),
            status: "200 OK",
            body: serde_json::to_vec(&sample_k1_payload(3600)).unwrap(),
        },
        FakeResponse::json_ok(&sample_k1_payload(3600)),
    ])
    .await;
    let fast_provider =
        HubIceServerProvider::with_timeout(&slow_hub.base_url, "k".to_owned(), Duration::from_millis(150)).unwrap();
    assert_eq!(fast_provider.ice_servers().await, expected_fallback);
    assert_eq!(fast_provider.ice_servers().await[0].urls, vec!["stun:turn.nomidocloud.com:3478"]);

    let closed_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed_port = closed_listener.local_addr().unwrap().port();
    drop(closed_listener);
    let closed_provider = HubIceServerProvider::new(&format!("http://127.0.0.1:{closed_port}"), "k".to_owned()).unwrap();
    assert_eq!(closed_provider.ice_servers().await, expected_fallback);
}

#[tokio::test]
async fn invalid_payloads_fall_back_without_caching() {
    let invalid_bodies = [
        b"{not valid json".to_vec(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [], "ttl_seconds": 3600 })).unwrap(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [{ "urls": ["stun:h:3478"] }], "ttl_seconds": MIN_TTL_SECONDS - 1 })).unwrap(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [{ "urls": ["stun:h:3478"] }], "ttl_seconds": MAX_TTL_SECONDS + 1 })).unwrap(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [{ "urls": [] }], "ttl_seconds": 3600 })).unwrap(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [{ "urls": ["http://h:3478"] }], "ttl_seconds": 3600 })).unwrap(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [{ "urls": ["stun:"] }], "ttl_seconds": 3600 })).unwrap(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [{ "urls": ["stun:h:3478 bad"] }], "ttl_seconds": 3600 })).unwrap(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [{ "urls": ["stun:h:3478\n"] }], "ttl_seconds": 3600 })).unwrap(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [{ "urls": ["turn:h:3478?transport=udp"], "credential": "c" }], "ttl_seconds": 3600 })).unwrap(),
        serde_json::to_vec(&serde_json::json!({ "ice_servers": [{ "urls": ["turn:h:3478?transport=udp"], "username": "u" }], "ttl_seconds": 3600 })).unwrap(),
    ];

    let mut responses: Vec<FakeResponse> = invalid_bodies.iter().map(|b| FakeResponse::status("200 OK", b)).collect();
    responses.push(FakeResponse::json_ok(&sample_k1_payload(3600)));

    let hub = FakeHubServer::start(responses).await;
    let provider = HubIceServerProvider::new(&hub.base_url, "k".to_owned()).unwrap();
    let expected_fallback = fallback_ice_servers("127.0.0.1");

    for _ in 0..invalid_bodies.len() {
        assert_eq!(provider.ice_servers().await, expected_fallback);
    }
    assert_eq!(provider.ice_servers().await[0].urls, vec!["stun:turn.nomidocloud.com:3478"]);

    assert!(validate_response(IceServersResponse {
        ice_servers: vec![cfg(&["turn:h:3478"], Some(""), Some("c"))],
        ttl_seconds: 3600,
    }).is_err());
}

#[tokio::test]
async fn peer_manager_uses_provider_and_all_transport_policy() {
    let stun_rtc = cfg(&["stun:127.0.0.1:3478"], None, None).to_rtc();
    assert_eq!(stun_rtc.urls, vec!["stun:127.0.0.1:3478"]);
    assert_eq!(stun_rtc.username, "");
    assert_eq!(stun_rtc.credential, "");

    let turn_rtc = cfg(&["turn:127.0.0.1:3478?transport=udp"], Some("u1"), Some("p1")).to_rtc();
    assert_eq!(turn_rtc.urls, vec!["turn:127.0.0.1:3478?transport=udp"]);
    assert_eq!(turn_rtc.username, "u1");
    assert_eq!(turn_rtc.credential, "p1");

    let hub = FakeHubServer::start(vec![FakeResponse::json_ok(&serde_json::json!({
        "ice_servers": [{ "urls": ["stun:127.0.0.1:3478"] }],
        "ttl_seconds": 3600
    }))])
    .await;
    let provider = Arc::new(HubIceServerProvider::new(&hub.base_url, "k".to_owned()).unwrap());
    let (sig_tx, _sig_rx) = mpsc::channel(16);
    let proxy = Arc::new(TunnelProxy::new("http://127.0.0.1:9"));
    let peer_manager = TunnelPeerManager::new(proxy, sig_tx, Vec::new())
        .with_ice_provider(Arc::clone(&provider))
        .with_udp_addrs(vec!["127.0.0.1:0".to_owned()]);

    let offerer_pc: Arc<dyn PeerConnection> = Arc::new(
        PeerConnectionBuilder::new()
            .with_configuration(RTCConfigurationBuilder::default().with_ice_servers(vec![]).build())
            .with_handler(Arc::new(NoopPeerHandler))
            .with_udp_addrs(vec!["127.0.0.1:0"])
            .build()
            .await
            .unwrap(),
    );
    drop(offerer_pc.create_data_channel("api", None).await.unwrap());
    let offer = offerer_pc.create_offer(None).await.unwrap();

    let answer_sdp = peer_manager.handle_offer(Uuid::new_v4(), offer.sdp).await.unwrap();
    assert!(RTCSessionDescription::answer(answer_sdp).is_ok());
    assert_eq!(hub.request_count(), 1);

    peer_manager.close_all().await;
    drop(offerer_pc.close().await);

    let peer_src = include_str!("peer.rs");
    assert!(peer_src.contains("RTCIceTransportPolicy::All"));
    assert!(!peer_src.contains("RTCIceTransportPolicy::Relay"));
}

#[test]
fn tunnel_disabled_skips_ice_provider_and_no_google_stun() {
    let mod_src = include_str!("mod.rs");
    let peer_src = include_str!("peer.rs");
    let ice_src = include_str!("ice_servers.rs");

    let guard_pos = mod_src.find("if !mode::tunnel_active()").unwrap();
    let provider_pos = mod_src.find("HubIceServerProvider::new").unwrap();
    assert!(guard_pos < provider_pos);

    let forbidden_host = concat!("stun.l.", "google.com");
    let forbidden_const = concat!("DEFAULT_", "STUN_URL");
    for src in [mod_src, peer_src, ice_src] {
        assert!(!src.contains(forbidden_host));
        assert!(!src.contains(forbidden_const));
    }
}

#[tokio::test]
async fn stun_only_hub_response_is_accepted_and_cached() {
    let stun_only = serde_json::json!({
        "ice_servers": [{ "urls": ["stun:stun.nomidocloud.com:3478"] }],
        "ttl_seconds": 3600
    });
    let hub = FakeHubServer::start(vec![FakeResponse::json_ok(&stun_only)]).await;
    let provider = HubIceServerProvider::new(&hub.base_url, "k".to_owned()).unwrap();

    let first = provider.ice_servers().await;
    let second = provider.ice_servers().await;
    assert_eq!(first, vec![cfg(&["stun:stun.nomidocloud.com:3478"], None, None)]);
    assert_eq!(first, second);
    assert_eq!(hub.request_count(), 1);
}

#[test]
fn hub_url_and_api_key_validation_enforces_https_and_non_empty_key() {
    assert_eq!(
        hub_http_base_and_host("https://hub.nomidocloud.com").unwrap(),
        ("https://hub.nomidocloud.com".to_owned(), "hub.nomidocloud.com".to_owned())
    );
    assert_eq!(
        hub_http_base_and_host("https://hub.nomidocloud.com:8443/prefix/").unwrap(),
        ("https://hub.nomidocloud.com:8443/prefix".to_owned(), "hub.nomidocloud.com".to_owned())
    );
    assert!(hub_http_base_and_host("http://localhost:8080").is_ok());
    assert!(hub_http_base_and_host("http://127.0.0.1:8080").is_ok());
    assert!(hub_http_base_and_host("http://[::1]:8080").is_ok());

    for bad in [
        "http://hub.nomidocloud.com",
        "http://10.0.0.5:8080",
        "ws://127.0.0.1:8080",
        "https://user@hub.nomidocloud.com",
        "https://user:pass@hub.nomidocloud.com",
        "https://hub.nomidocloud.com?q=1",
        "https://hub.nomidocloud.com#frag",
        "not-a-url",
    ] {
        assert!(hub_http_base_and_host(bad).is_err(), "expected error for {bad}");
    }

    assert!(HubIceServerProvider::new("https://hub.nomidocloud.com", String::new()).is_err());
    assert!(HubIceServerProvider::new("https://hub.nomidocloud.com", "   ".to_owned()).is_err());
}

#[tokio::test]
async fn secrets_never_logged_or_printed_in_debug() {
    let logger_installed = log::set_logger(&LOG_CAPTURER).is_ok();
    if logger_installed {
        log::set_max_level(log::LevelFilter::Trace);
        if let Ok(mut guard) = LOG_CAPTURER.records.lock() {
            guard.clear();
        }
    }

    let hub = FakeHubServer::start(vec![
        FakeResponse::json_ok(&sample_k1_payload(3600)),
        FakeResponse::status("401 Unauthorized", b"{\"error\":\"SECRETCRED test-api-key\"}"),
    ])
    .await;
    let provider = HubIceServerProvider::new(&hub.base_url, "test-api-key".to_owned()).unwrap();

    let servers = provider.ice_servers_at(1_700_000_000).await;
    let cfg_debug = format!("{servers:?}");
    let provider_debug = format!("{provider:?}");
    assert!(!cfg_debug.contains("SECRETCRED"));
    assert!(!cfg_debug.contains("1700000000:abc"));
    assert!(cfg_debug.contains("<redacted>"));
    assert!(!provider_debug.contains("test-api-key"));

    drop(provider.ice_servers_at(1_700_003_200).await);

    if logger_installed {
        let joined = LOG_CAPTURER.records.lock().unwrap().join("\n");
        assert!(joined.contains("Hub ICE servers refreshed"));
        assert!(joined.contains("Hub ICE servers unavailable"));
        assert!(!joined.contains("SECRETCRED"));
        assert!(!joined.contains("1700000000:abc"));
        assert!(!joined.contains("test-api-key"));
    }
}
