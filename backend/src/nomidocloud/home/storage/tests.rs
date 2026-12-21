    use super::*;
    use std::{
        fmt::Write as _,
        sync::atomic::{AtomicUsize, Ordering},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    const UID: &str = "11111111-2222-3333-4444-555555555555";

    type MockResponse = (u16, Vec<(&'static str, &'static str)>, String);
    type MockServer = (
        String,
        std::sync::Arc<AtomicUsize>,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    );

    async fn spawn_http_mock(responses: Vec<MockResponse>) -> MockServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = std::sync::Arc::new(AtomicUsize::new(0));
        let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let hits_clone = std::sync::Arc::clone(&hits);
        let requests_clone = std::sync::Arc::clone(&requests);
        tokio::spawn(async move {
            for (status, headers, body) in responses {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                hits_clone.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                let request_line = String::from_utf8_lossy(&buf[..n]);
                if let Some(target) = request_line.split_whitespace().nth(1) {
                    requests_clone.lock().unwrap().push(target.to_owned());
                }
                let mut head = format!("HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
                for (k, v) in headers {
                    write!(head, "{k}: {v}\r\n").unwrap();
                }
                head.push_str("\r\n");
                drop(stream.write_all(head.as_bytes()).await);
                drop(stream.write_all(body.as_bytes()).await);
            }
        });
        (format!("http://{addr}"), hits, requests)
    }

    #[test]
    fn path_validation_accepts_clean_and_rejects_traversal_and_control_chars() {
        assert!(validate_storage_path("/srv/home/alice").is_ok());
        assert!(validate_storage_path("relative/path").is_err());
        assert!(validate_storage_path("/").is_err());
        assert!(validate_storage_path("/srv/../etc").is_err());
        assert!(validate_storage_path("/srv/home/..").is_err());
        assert!(validate_storage_path("/srv/home/./a").is_err());
        assert!(validate_storage_path("/srv/home/a\0b").is_err());
        assert!(validate_storage_path("/srv/home/a\nb").is_err());
        assert!(validate_storage_path("/srv/home/a?x=1").is_err());
        assert!(validate_storage_path("/srv/home/a#frag").is_err());

        let sub = app_subdir("/srv/home/alice", HomeStorageKind::Attachments, "cipher-1", "att-1").unwrap();
        assert_eq!(sub, PathBuf::from("/srv/home/alice/attachments/cipher-1/att-1"));
        let send_sub = app_subdir("/srv/home/alice", HomeStorageKind::Sends, "send-1", "file-1").unwrap();
        assert_eq!(send_sub, PathBuf::from("/srv/home/alice/sends/send-1/file-1"));

        assert!(app_subdir("/srv/home/alice", HomeStorageKind::Attachments, "../evil", "att-1").is_err());
        assert!(app_subdir("/srv/home/alice", HomeStorageKind::Attachments, "cipher-1", "a/b").is_err());
        assert!(app_subdir("/srv/home/alice", HomeStorageKind::Attachments, "cipher-1", "").is_err());
    }

    #[test]
    fn app_root_prefers_c1_app_path_and_falls_back_to_legacy_password_dir() {
        let f10 = HomeStorageInfo {
            path: "/storage/default/homes/alice".to_owned(),
            app_path: Some("/storage/default/homes/alice/apps/vault".to_owned()),
            read_only: false,
        };
        assert_eq!(f10.app_root().unwrap().as_ref(), "/storage/default/homes/alice/apps/vault");
        let legacy = HomeStorageInfo { path: "/srv/home/alice".to_owned(), app_path: None, read_only: false };
        assert_eq!(legacy.app_root().unwrap().as_ref(), "/srv/home/alice/password");
        let evil = HomeStorageInfo {
            path: "/storage/default/homes/alice".to_owned(),
            app_path: Some("/storage/../evil".to_owned()),
            read_only: false,
        };
        assert!(matches!(evil.app_root(), Err(HomeStorageError::InvalidPath(_))));
    }

    #[test]
    fn strict_uuid_validation() {
        assert_eq!(validate_uuid("11111111-2222-3333-4444-555555555555").as_deref(), Some(UID));
        assert_eq!(validate_uuid("11111111-2222-3333-4444-555555555555".to_uppercase().as_str()).as_deref(), Some(UID));
        assert!(validate_uuid("11111111222233334444555555555555").is_none());
        assert!(validate_uuid("../11111111-2222-3333-4444-555555555555").is_none());
        assert!(validate_uuid("not-a-uuid").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn posix_permissions_0750_and_0640() {
        use std::os::unix::fs::PermissionsExt as _;

        let tmp = std::env::temp_dir().join(format!("nomido_home_perms_{}", uuid::Uuid::new_v4()));
        let nested = tmp.join("password/attachments/cipher-1");
        ensure_dir_0750(&nested).unwrap();
        for dir in [tmp.join("password"), tmp.join("password/attachments"), nested.clone()] {
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o750, "expected 0o750 on {}", dir.display());
        }
        let file = nested.join("att-1");
        // Mode must be right at creation, without a follow-up chmod.
        drop(file_open_options_0640(false).open(&file).unwrap());
        let file_mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(file_mode, 0o640);
        drop(std::fs::remove_dir_all(&tmp));
    }

    #[tokio::test]
    async fn storage_cache_hits_invalidates_and_rejects_redirects_and_404() {
        let (base_url, hits, _requests) = spawn_http_mock(vec![
            (200, vec![("Content-Type", "application/json")], r#"{"path":"/srv/home/alice","read_only":false}"#.to_owned()),
            (200, vec![("Content-Type", "application/json")], r#"{"path":"/srv/home/alice-new","read_only":true}"#.to_owned()),
            (302, vec![("Location", "http://127.0.0.1:9/evil")], String::new()),
            (404, vec![], String::new()),
        ])
        .await;

        let cache = DashMap::new();
        let now = Instant::now();
        let first = resolve_with_cache_and_url(&cache, &base_url, UID, now).await.unwrap();
        assert_eq!(first, HomeStorageInfo { path: "/srv/home/alice".to_owned(), app_path: None, read_only: false });
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Within 60s TTL -> cache hit, no HTTP call
        let second = resolve_with_cache_and_url(&cache, &base_url, UID, now + Duration::from_secs(30)).await.unwrap();
        assert_eq!(second, first);
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Cache invalidated -> fetches updated path & read_only flag
        cache.remove(UID);
        let refreshed = resolve_with_cache_and_url(&cache, &base_url, UID, Instant::now()).await.unwrap();
        assert_eq!(refreshed, HomeStorageInfo { path: "/srv/home/alice-new".to_owned(), app_path: None, read_only: true });
        assert!(matches!(ensure_writable(&refreshed), Err(HomeStorageError::ReadOnly)));
        assert_eq!(hits.load(Ordering::SeqCst), 2);

        // Redirect rejected
        cache.remove(UID);
        let redir_err = resolve_with_cache_and_url(&cache, &base_url, UID, Instant::now()).await.unwrap_err();
        assert!(matches!(redir_err, HomeStorageError::Unavailable(_)));

        // 404 -> UnknownUser and clears cache
        cache.insert(UID.to_owned(), CachedStorage { info: refreshed, fetched_at: Instant::now() });
        let expired = Instant::now() + STORAGE_CACHE_TTL + Duration::from_secs(1);
        let err = resolve_with_cache_and_url(&cache, &base_url, UID, expired).await.unwrap_err();
        assert_eq!(err, HomeStorageError::UnknownUser);
        assert!(!cache.contains_key(UID));
    }

    #[tokio::test]
    async fn c1_request_sends_app_password_and_uses_returned_app_path() {
        let home = format!("/storage/default/homes/{UID}");
        let vault = format!("{home}/apps/vault");
        let (base_url, _hits, requests) = spawn_http_mock(vec![(
            200,
            vec![("Content-Type", "application/json")],
            format!(r#"{{"path":"{home}","app_path":"{vault}","read_only":false}}"#),
        )])
        .await;

        let cache = DashMap::new();
        let info = resolve_with_cache_and_url(&cache, &base_url, UID, Instant::now()).await.unwrap();

        // The request URL carries the C-1 `?app=password` query.
        let reqs = requests.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0], format!("/internal/users/{UID}/storage?app=password"));
        drop(reqs);

        // The returned per-app path is used and validated.
        assert_eq!(info.app_path.as_deref(), Some(vault.as_str()));
        let file = app_subdir(info.app_root().unwrap().as_ref(), HomeStorageKind::Attachments, "cipher-1", "att-1").unwrap();
        assert_eq!(file, PathBuf::from(format!("{vault}/attachments/cipher-1/att-1")));
    }

    #[tokio::test]
    async fn c1_invalid_app_400_maps_to_typed_error_and_bad_app_path_is_rejected() {
        let (base_url, _hits, requests) = spawn_http_mock(vec![
            (400, vec![("Content-Type", "application/json")], r#"{"error":"INVALID_APP"}"#.to_owned()),
            (400, vec![("Content-Type", "application/json")], r#"{"error":"INVALID_UUID"}"#.to_owned()),
            (
                200,
                vec![("Content-Type", "application/json")],
                format!(r#"{{"path":"/storage/default/homes/{UID}","app_path":"/storage/../evil","read_only":false}}"#),
            ),
        ])
        .await;

        let cache = DashMap::new();
        // 400 INVALID_APP (E4: app uninstalled/unknown) -> typed error, not cached.
        let err = resolve_with_cache_and_url(&cache, &base_url, UID, Instant::now()).await.unwrap_err();
        assert_eq!(err, HomeStorageError::InvalidApp);
        assert!(!cache.contains_key(UID));
        assert_eq!(requests.lock().unwrap()[0], format!("/internal/users/{UID}/storage?app=password"));

        // Other 400 codes stay generic unavailable.
        let err = resolve_with_cache_and_url(&cache, &base_url, UID, Instant::now()).await.unwrap_err();
        assert!(matches!(err, HomeStorageError::Unavailable(_)));

        // A traversal-bearing app_path fails path-safety validation.
        let err = resolve_with_cache_and_url(&cache, &base_url, UID, Instant::now()).await.unwrap_err();
        assert!(matches!(err, HomeStorageError::InvalidPath(_)));
    }
