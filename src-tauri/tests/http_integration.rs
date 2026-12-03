use lan_download_station_lib::messages::{MessageItem, MessageManager};
use lan_download_station_lib::server::auth::PinAuthGuard;
use lan_download_station_lib::server::routes::{build_router, HttpAppState};
use lan_download_station_lib::shares::{CreateShareInput, ShareManager, ShareStatus};
use lan_download_station_lib::storage::sqlite::AppSettings;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use tempfile::TempDir;
use tokio::net::TcpListener;

async fn spawn_test_server(
    manager: Arc<ShareManager>,
) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let message_manager = Arc::new(MessageManager::new(None).unwrap());
    let (addr, handle, _) = spawn_test_server_with_messages(manager, message_manager).await;
    (addr, handle)
}

async fn spawn_test_server_with_messages(
    manager: Arc<ShareManager>,
    message_manager: Arc<MessageManager>,
) -> (SocketAddr, tokio::task::JoinHandle<()>, String) {
    let settings = AppSettings::default();
    let code = settings.message_code.clone();
    let state = HttpAppState {
        manager,
        message_manager,
        auth_guard: Arc::new(PinAuthGuard::new()),
        settings: Arc::new(RwLock::new(settings)),
    };
    let router = build_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    (addr, handle, code)
}

#[tokio::test]
async fn test_full_download_range_security_and_stop() {
    let dir = TempDir::new().unwrap();
    let shared_dir = dir.path().join("shared");
    std::fs::create_dir_all(&shared_dir).unwrap();
    let file_path = shared_dir.join("中文 测试.txt");
    let content = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    std::fs::write(&file_path, content).unwrap();

    let secret_outside = dir.path().join("secret.txt");
    std::fs::write(&secret_outside, b"TOP_SECRET").unwrap();

    let manager = Arc::new(ShareManager::new(None).unwrap());
    let summary = manager
        .create_share(CreateShareInput {
            paths: vec![shared_dir.to_string_lossy().to_string()],
            display_name: Some("测试目录".into()),
            is_public_listed: Some(false),
            pin: None,
            expires_in_seconds: None,
            max_downloads: None,
        })
        .unwrap();

    assert_eq!(summary.token.len(), 4);
    assert!(summary
        .token
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));

    let (addr, handle) = spawn_test_server(manager.clone()).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let base = format!("http://{addr}/{}", summary.token);

    // 1. Healthz
    let health = client
        .get(format!("http://{addr}/healthz"))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), 200);

    // 2. Full download with Chinese + space filename
    let res = client
        .get(format!("{base}/f/%E4%B8%AD%E6%96%87%20%E6%B5%8B%E8%AF%95.txt?download=1"))
        .send()
        .await
        .unwrap();
    let status = res.status();
    if status != 200 {
        let body = res.text().await.unwrap();
        panic!("expected 200, got {status}: {body}");
    }
    assert_eq!(res.bytes().await.unwrap().as_ref(), content);

    // 3. Range 206 Partial Content
    let range_res = client
        .get(format!("{base}/f/%E4%B8%AD%E6%96%87%20%E6%B5%8B%E8%AF%95.txt"))
        .header("Range", "bytes=10-19")
        .send()
        .await
        .unwrap();
    assert_eq!(range_res.status(), 206);
    assert_eq!(range_res.bytes().await.unwrap().as_ref(), b"ABCDEFGHIJ");

    // 4. Out-of-bounds Range -> 416
    let bad_range = client
        .get(format!("{base}/f/%E4%B8%AD%E6%96%87%20%E6%B5%8B%E8%AF%95.txt"))
        .header("Range", "bytes=9999-10000")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_range.status(), 416);

    // 5. Path traversal blocked (either router 404 after URL normalization or handler 403)
    let trav = client
        .get(format!("{base}/f/%2e%2e/secret.txt"))
        .send()
        .await
        .unwrap();
    assert!(trav.status() == 403 || trav.status() == 404);

    let trav_backslash = client
        .get(format!("{base}/f/..%5csecret.txt"))
        .send()
        .await
        .unwrap();
    assert_eq!(trav_backslash.status(), 403);

    // 6. Streaming ZIP archive
    let zip_res = client
        .get(format!("{base}/archive"))
        .send()
        .await
        .unwrap();
    assert_eq!(zip_res.status(), 200);
    let zip_bytes = zip_res.bytes().await.unwrap();
    assert!(zip_bytes.starts_with(b"PK"));

    // 7. Stop share -> 403
    manager
        .set_share_status(&summary.id, ShareStatus::Stopped)
        .unwrap();
    let stopped = client
        .get(format!("{base}/f/%E4%B8%AD%E6%96%87%20%E6%B5%8B%E8%AF%95.txt"))
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), 403);

    handle.abort();
}

#[tokio::test]
async fn test_pin_auth_and_rate_limit() {
    let dir = TempDir::new().unwrap();
    let file_path = dir.path().join("hello.txt");
    std::fs::write(&file_path, b"hello pin").unwrap();

    let manager = Arc::new(ShareManager::new(None).unwrap());
    let summary = manager
        .create_share(CreateShareInput {
            paths: vec![file_path.to_string_lossy().to_string()],
            display_name: None,
            is_public_listed: Some(false),
            pin: Some("1234".into()),
            expires_in_seconds: None,
            max_downloads: None,
        })
        .unwrap();

    let (addr, handle) = spawn_test_server(manager).await;
    let client = reqwest::Client::builder()
        .no_proxy()
        .cookie_store(true)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let base = format!("http://{addr}/{}", summary.token);

    // Unauthorized file download
    let unauth = client
        .get(format!("{base}/f/hello.txt"))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), 401);

    // 5 wrong attempts -> 6th gets 429
    for _ in 0..5 {
        let wrong = client
            .post(format!("{base}/auth"))
            .form(&[("pin", "0000")])
            .send()
            .await
            .unwrap();
        assert_eq!(wrong.status(), 401);
    }
    let locked = client
        .post(format!("{base}/auth"))
        .form(&[("pin", "1234")])
        .send()
        .await
        .unwrap();
    assert_eq!(locked.status(), 429);

    handle.abort();
}

#[tokio::test]
async fn test_message_stream_sync_and_sse() {
    let dir = TempDir::new().unwrap();
    let file_path = dir.path().join("demo.txt");
    std::fs::write(&file_path, b"demo").unwrap();

    let manager = Arc::new(ShareManager::new(None).unwrap());
    let file_share = manager
        .create_share(CreateShareInput {
            paths: vec![file_path.to_string_lossy().to_string()],
            display_name: Some("单文件".into()),
            is_public_listed: Some(true),
            pin: None,
            expires_in_seconds: None,
            max_downloads: None,
        })
        .unwrap();

    let message_manager = Arc::new(MessageManager::new(None).unwrap());
    let (addr, handle, code) =
        spawn_test_server_with_messages(manager, message_manager.clone()).await;

    assert_eq!(code.len(), 4);
    assert!(code
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));

    let client = reqwest::Client::builder()
        .no_proxy()
        .cookie_store(true)
        .build()
        .unwrap();

    // 0. All file HTML pages include the 2:1 message split toggle
    for url in [
        format!("http://{addr}/"),
        format!("http://{addr}/{}", file_share.token),
    ] {
        let page = client.get(&url).send().await.unwrap().text().await.unwrap();
        assert!(page.contains("js-msg-split"), "missing split toggle in {url}");
        assert!(
            page.contains("minmax(0, 2fr) minmax(0, 1fr)"),
            "missing 2:1 grid in {url}"
        );
    }

    // Push a message with characters that require script-tag escaping
    let pushed = message_manager
        .push_message("hello </script> world & copy".to_string())
        .unwrap();

    // 1. Unauthorized requests to /messages and API/SSE
    let auth_gate_html = client
        .get(format!("http://{addr}/messages"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(auth_gate_html.contains("消息流访问验证"));

    let unauth_api = client
        .get(format!("http://{addr}/messages/api/list"))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth_api.status(), 401);

    let unauth_send = client
        .post(format!("http://{addr}/messages/api/send"))
        .header("Content-Type", "application/json")
        .body(r#"{"content":"unauthorized reply"}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(unauth_send.status(), 401);

    // 2. Wrong 4-char code -> 401
    let wrong_code = if code == "0000" { "1111" } else { "0000" };
    let bad_auth = client
        .post(format!("http://{addr}/messages/auth"))
        .header("Content-Type", "application/json")
        .body(format!(r#"{{"code":"{wrong_code}"}}"#))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_auth.status(), 401);

    // 3. Valid 4-char code -> 200 and sets cookie
    let ok_auth = client
        .post(format!("http://{addr}/messages/auth"))
        .header("Content-Type", "application/json")
        .body(format!(r#"{{"code":"{code}"}}"#))
        .send()
        .await
        .unwrap();
    assert_eq!(ok_auth.status(), 200);

    // 4. HTML page renders and includes escaped initial JSON + copy helper
    let html_res = client
        .get(format!("http://{addr}/messages"))
        .send()
        .await
        .unwrap();
    assert_eq!(html_res.status(), 200);
    let html = html_res.text().await.unwrap();
    assert!(html.contains("消息流"));
    assert!(html.contains("一键复制"));
    assert!(html.contains("toggle-split"));
    assert!(html.contains("minmax(0, 2fr) minmax(0, 1fr)"));
    assert!(html.contains("\\u003c/script\\u003e"));

    // 5. JSON API returns latest messages
    let list_res = client
        .get(format!("http://{addr}/messages/api/list"))
        .send()
        .await
        .unwrap();
    assert_eq!(list_res.status(), 200);
    let list_body = list_res.text().await.unwrap();
    let items: Vec<MessageItem> = serde_json::from_str(&list_body).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, pushed.id);
    assert_eq!(items[0].content, "hello </script> world & copy");

    // 6. SSE endpoint streams initial snapshot and live updates
    let mut sse_res = client
        .get(format!("http://{addr}/messages/events"))
        .send()
        .await
        .unwrap();
    assert_eq!(sse_res.status(), 200);
    let first_chunk = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        sse_res.chunk(),
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    let first_text = String::from_utf8_lossy(&first_chunk);
    assert!(first_text.contains("event: messages"));
    assert!(first_text.contains(&pushed.id));

    // Push second message from desktop and verify SSE pushes it immediately
    let second = message_manager
        .push_message("second synced text".to_string())
        .unwrap();
    let second_chunk = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        sse_res.chunk(),
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    let second_text = String::from_utf8_lossy(&second_chunk);
    assert!(second_text.contains(&second.id));
    assert!(second_text.contains("second synced text"));

    // 7. Send message back from HTML -> stored & pushed over SSE
    let web_send = client
        .post(format!("http://{addr}/messages/api/send"))
        .header("Content-Type", "application/json")
        .body(r#"{"content":"reply from html"}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(web_send.status(), 200);
    let sent_item: MessageItem =
        serde_json::from_str(&web_send.text().await.unwrap()).unwrap();
    assert_eq!(sent_item.content, "reply from html");
    assert!(sent_item.sender.starts_with("web ("));

    let third_chunk = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        sse_res.chunk(),
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    let third_text = String::from_utf8_lossy(&third_chunk);
    assert!(third_text.contains(&sent_item.id));
    assert!(third_text.contains("reply from html"));

    // 8. Push file attachment in message stream -> SSE + download + Range 206
    let attach_path = dir.path().join("msg_attach.txt");
    std::fs::write(&attach_path, b"0123456789MESSAGEFILE").unwrap();
    let file_msg = message_manager
        .push_files(
            Some("附件说明".into()),
            vec![attach_path.to_string_lossy().to_string()],
        )
        .unwrap();
    assert_eq!(file_msg.attachments.len(), 1);
    let att = &file_msg.attachments[0];
    assert_eq!(att.name, "msg_attach.txt");

    let fourth_chunk = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        sse_res.chunk(),
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    let fourth_text = String::from_utf8_lossy(&fourth_chunk);
    assert!(fourth_text.contains("msg_attach.txt"));

    let dl_att = client
        .get(format!(
            "http://{addr}/messages/f/{}/{}?download=1",
            file_msg.id, att.id
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(dl_att.status(), 200);
    assert_eq!(dl_att.bytes().await.unwrap().as_ref(), b"0123456789MESSAGEFILE");

    let range_att = client
        .get(format!("http://{addr}/messages/f/{}/{}", file_msg.id, att.id))
        .header("Range", "bytes=10-16")
        .send()
        .await
        .unwrap();
    assert_eq!(range_att.status(), 206);
    assert_eq!(range_att.bytes().await.unwrap().as_ref(), b"MESSAGE");

    handle.abort();
}

#[tokio::test]
async fn test_range_max_downloads_empty_file_and_same_name_child() {
    let dir = TempDir::new().unwrap();
    let docs_dir = dir.path().join("docs");
    std::fs::create_dir_all(&docs_dir).unwrap();
    // Child file with the same name as the shared directory
    std::fs::write(docs_dir.join("docs"), b"0123456789").unwrap();
    // 0-byte file
    std::fs::write(docs_dir.join("empty.html"), b"").unwrap();

    let manager = Arc::new(ShareManager::new(None).unwrap());
    let dir_share = manager
        .create_share(CreateShareInput {
            paths: vec![docs_dir.to_string_lossy().to_string()],
            display_name: None,
            is_public_listed: Some(false),
            pin: None,
            expires_in_seconds: None,
            max_downloads: Some(1),
        })
        .unwrap();

    let empty_share = manager
        .create_share(CreateShareInput {
            paths: vec![docs_dir.join("empty.html").to_string_lossy().to_string()],
            display_name: None,
            is_public_listed: Some(false),
            pin: None,
            expires_in_seconds: None,
            max_downloads: Some(1),
        })
        .unwrap();

    let (addr, handle) = spawn_test_server(manager.clone()).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    // 1. Same-name child file inside single-dir root + multi-range with max_downloads=1
    let p1 = client
        .get(format!("http://{addr}/{}/f/docs", dir_share.token))
        .header("Range", "bytes=0-4")
        .send()
        .await
        .unwrap();
    assert_eq!(p1.status(), 206);
    assert_eq!(p1.bytes().await.unwrap().as_ref(), b"01234");

    // Second range chunk must NOT be blocked by max_downloads=1
    let p2 = client
        .get(format!("http://{addr}/{}/f/docs", dir_share.token))
        .header("Range", "bytes=5-9")
        .send()
        .await
        .unwrap();
    assert_eq!(p2.status(), 206);
    assert_eq!(p2.bytes().await.unwrap().as_ref(), b"56789");

    tokio::time::sleep(std::time::Duration::from_millis(30)).await;

    // After final byte is delivered, max_downloads=1 is reached
    let p3 = client
        .get(format!("http://{addr}/{}/f/docs", dir_share.token))
        .send()
        .await
        .unwrap();
    assert_eq!(p3.status(), 403);

    // 2. Empty file includes security headers and respects max_downloads=1
    let empty_res = client
        .get(format!("http://{addr}/{}/f/empty.html", empty_share.token))
        .send()
        .await
        .unwrap();
    assert_eq!(empty_res.status(), 200);
    assert_eq!(
        empty_res.headers().get("x-content-type-options").and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        empty_res.headers().get("content-security-policy").and_then(|v| v.to_str().ok()),
        Some("sandbox")
    );
    assert!(empty_res.bytes().await.unwrap().is_empty());

    let empty_again = client
        .get(format!("http://{addr}/{}/f/empty.html", empty_share.token))
        .send()
        .await
        .unwrap();
    assert_eq!(empty_again.status(), 403);

    handle.abort();
}
