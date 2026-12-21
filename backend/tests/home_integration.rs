//! Black-box Home-mode integration suite: boots the real server binary with `NOMIDO_HOME_ID`
//! and exercises the Home HTTP surface over loopback (C-1 version, session probe, internal routes).

use std::{
    fmt::Write as _,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const HOME_ID: &str = "home-it-1";
const PROVISIONING_TOKEN: &str = "it-provisioning-token-0123456789";
const USER_ID: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

struct Server {
    child: Child,
    port: u16,
    data: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
        drop(std::fs::remove_dir_all(&self.data));
    }
}

struct Reply {
    status: u16,
    head: String,
    body: String,
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").expect("bind").local_addr().expect("addr").port()
}

fn http(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&str>) -> std::io::Result<Reply> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (k, v) in headers {
        write!(req, "{k}: {v}\r\n").expect("write header");
    }
    if let Some(b) = body {
        write!(req, "Content-Type: application/json\r\nContent-Length: {}\r\n", b.len()).expect("write header");
    }
    req.push_str("\r\n");
    if let Some(b) = body {
        req.push_str(b);
    }
    stream.write_all(req.as_bytes())?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw)?;
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((raw.as_str(), ""));
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    Ok(Reply {
        status,
        head: head.to_ascii_lowercase(),
        body: body.to_owned(),
    })
}

fn start_server(tag: &str) -> Server {
    let port = free_port();
    let data = std::env::temp_dir().join(format!("nomido-home-it-{tag}-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&data));
    std::fs::create_dir_all(&data).expect("data dir");
    let child = Command::new(env!("CARGO_BIN_EXE_nomidocloud-password"))
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("NOMIDO_HOME_ID", HOME_ID)
        .env("DATA_FOLDER", &data)
        .env("HOME_PROVISIONING_TOKEN", PROVISIONING_TOKEN)
        .env("WEB_VAULT_ENABLED", "false")
        .env("DOMAIN", format!("http://127.0.0.1:{port}"))
        .env("ROCKET_ADDRESS", "127.0.0.1")
        .env("ROCKET_PORT", port.to_string())
        .env("WEB_BUILD_ID", "it-build")
        .env("MIN_MOBILE_VERSION", "2.3.4")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn server");
    let mut server = Server { child, port, data };
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        if let Ok(Some(status)) = server.child.try_wait() {
            panic!("server exited early: {status}");
        }
        if http(port, "GET", "/alive", &[], None).is_ok_and(|r| r.status == 200) {
            return server;
        }
        assert!(Instant::now() < deadline, "server did not become ready in time");
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn bearer() -> String {
    format!("Bearer {PROVISIONING_TOKEN}")
}

#[test]
fn home_mode_http_surface() {
    let srv = start_server("surface");
    let port = srv.port;

    // C-1 version payload with no-store.
    let r = http(port, "GET", "/api/version", &[], None).expect("version");
    assert_eq!(r.status, 200);
    assert!(r.head.contains("cache-control: no-store"), "head: {}", r.head);
    let v: serde_json::Value = serde_json::from_str(&r.body).expect("version json");
    assert_eq!(v["web_build_id"], "it-build");
    assert_eq!(v["min_mobile_version"], "2.3.4");
    assert!(v["version"].as_str().is_some_and(|s| s.split('.').count() == 3));
    assert!(v["api_level"].is_number());

    // Session probe fails closed with JSON 401.
    let r = http(port, "GET", "/__nomido/session", &[], None).expect("session");
    assert_eq!(r.status, 401);
    assert!(r.head.contains("application/json"));
    assert!(r.head.contains("cache-control: no-store"));
    let v: serde_json::Value = serde_json::from_str(&r.body).expect("session json");
    assert_eq!(v["error"], "NOT_SIGNED_IN");

    // Home portal framing is allowed through CSP frame-ancestors.
    let r = http(port, "GET", "/alive", &[], None).expect("alive");
    assert!(r.head.contains("frame-ancestors"), "head: {}", r.head);
    assert!(r.head.contains("https://nomidocloud.com"));
    assert!(r.head.contains("x-frame-options: sameorigin"));
}

#[test]
fn internal_routes_enforce_guards_and_provisioning() {
    let srv = start_server("internal");
    let port = srv.port;
    let user_path = format!("/internal/home/users/{USER_ID}");
    let body = r#"{"username":"alice","email":"alice@example.com","name":"Alice","role":"member"}"#;
    let auth = bearer();

    // Tunnelled requests are rejected before any credential check.
    let r = http(port, "PUT", &user_path, &[("Authorization", &auth), ("x-webrtc-tunnel", "1")], Some(body))
        .expect("tunnel");
    assert_eq!(r.status, 403);
    assert!(r.body.contains("INTERNAL_ONLY"));

    // Missing / wrong bearer.
    let r = http(port, "PUT", &user_path, &[], Some(body)).expect("no bearer");
    assert_eq!(r.status, 401);
    let r = http(port, "PUT", &user_path, &[("Authorization", "Bearer wrong")], Some(body)).expect("bad bearer");
    assert_eq!(r.status, 401);

    // Invalid UUID.
    let r = http(port, "PUT", "/internal/home/users/not-a-uuid", &[("Authorization", &auth)], Some(body))
        .expect("bad uuid");
    assert_eq!(r.status, 400);

    // Idempotent upsert, then delete, then unknown user.
    for _ in 0..2 {
        let r = http(port, "PUT", &user_path, &[("Authorization", &auth)], Some(body)).expect("upsert");
        assert_eq!(r.status, 200, "body: {}", r.body);
        assert!(r.body.contains("\"ok\":true"));
    }
    let r = http(port, "DELETE", &user_path, &[("Authorization", &auth)], None).expect("delete");
    assert_eq!(r.status, 200);
    let other = "/internal/home/users/11111111-2222-4333-8444-555555555555";
    let r = http(port, "DELETE", other, &[("Authorization", &auth)], None).expect("delete unknown");
    assert_eq!(r.status, 404);

    // home-moved: invalid UUID rejected, valid UUID accepted (refresh is best-effort).
    let r = http(port, "POST", "/internal/home-moved", &[], Some(r#"{"user_uuid":"nope"}"#)).expect("moved bad");
    assert_eq!(r.status, 400);
    let moved = format!(r#"{{"user_uuid":"{USER_ID}"}}"#);
    let r = http(port, "POST", "/internal/home-moved", &[], Some(&moved)).expect("moved");
    assert_eq!(r.status, 200);
    let r = http(port, "POST", "/internal/home-moved", &[("x-webrtc-tunnel", "1")], Some(&moved)).expect("moved tunnel");
    assert_eq!(r.status, 403);
}
