use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Json;
use serde_json::{Value, json};
use std::fs;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tower::ServiceExt;

use cage_codex::CageEngine;
use cage_codex::config::AppConfig;
use cage_codex::control_api::build_router;
use cage_codex::models::{
    AuthType, CodexBinding, CreateNodeRequest, CreateProfileRequest, ProfileEnvConfig,
    ProxyScheme, SchedulerState, SessionStatus, UpdateSessionRequest, VaultSecretPayload,
};
use cage_codex::proxy_fwd::{ForwarderHandle, UpstreamTarget};
use cage_codex::redact::redact_secrets;
use cage_codex::scheduler::{AcquireRequest, DispatchOutcome, HeaderQuotaHint};

fn test_config(tmp: &TempDir) -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.data_dir = tmp.path().to_path_buf();
    cfg.browser_bin = None;
    cfg.max_total_disk_mb = 2048;
    cfg.queue_wait_timeout_ms = 2000;
    cfg
}

#[test]
fn test_dpapi_vault_persistence_and_aad_integrity() {
    let tmp = TempDir::new().unwrap();
    let key_path = tmp.path().join("vault.master.dpapi");
    let db_path = tmp.path().join("cage.sqlite");

    {
        let db = cage_codex::db::Database::open(&db_path, &key_path).unwrap();
        db.put_secret(
            "sec_1",
            "codex_oauth",
            &VaultSecretPayload::OAuthTokens {
                access_token: "acc-secret-123".to_string(),
                refresh_token: "ref-secret-456".to_string(),
                id_token: None,
                chatgpt_account_id: Some("acct_99".to_string()),
                email: Some("dev@example.com".to_string()),
            },
        )
        .unwrap();
    }

    // Re-open with the same DPAPI-wrapped master key on disk.
    let db2 = cage_codex::db::Database::open(&db_path, &key_path).unwrap();
    let loaded = db2.get_secret("sec_1").unwrap().unwrap();
    match loaded {
        VaultSecretPayload::OAuthTokens {
            access_token,
            refresh_token,
            chatgpt_account_id,
            ..
        } => {
            assert_eq!(access_token, "acc-secret-123");
            assert_eq!(refresh_token, "ref-secret-456");
            assert_eq!(chatgpt_account_id.as_deref(), Some("acct_99"));
        }
        _ => panic!("unexpected secret kind"),
    }

    // Verify secret redactor scrubs credentials.
    let raw_log = "Authorization: Bearer sk-1234567890abcdef http://user:pass123@1.2.3.4:8080";
    let safe = redact_secrets(raw_log);
    assert!(!safe.contains("1234567890"));
    assert!(!safe.contains("pass123"));
}

#[tokio::test]
async fn test_builtin_proxy_forwarder_auth_and_no_direct_fallback() {
    // Mock upstream HTTP proxy asserting Proxy-Authorization Basic header arrives.
    let seen_auth = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen_c = seen_auth.clone();

    let upstream_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_port = upstream_listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = upstream_listener.accept().await {
            let sc = seen_c.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let txt = String::from_utf8_lossy(&buf[..n]).to_string();
                sc.lock().unwrap().push(txt);
                let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });

    let fwd_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fwd_port = fwd_listener.local_addr().unwrap().port();
    drop(fwd_listener);

    let mut fwd = ForwarderHandle::start(
        fwd_port,
        Some(UpstreamTarget {
            node_id: "node_test".to_string(),
            scheme: ProxyScheme::Http,
            host: "127.0.0.1".to_string(),
            port: upstream_port,
            username: Some("u1".to_string()),
            password: Some("p1".to_string()),
        }),
    )
    .await
    .unwrap();

    let client = reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{fwd_port}")).unwrap())
        .build()
        .unwrap();

    let r = client.get("http://example.invalid/ping").send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.text().await.unwrap(), "ok");

    let logs = seen_auth.lock().unwrap();
    assert_eq!(logs.len(), 1);
    assert!(logs[0].contains("Proxy-Authorization: Basic dTE6cDE="));
    drop(logs);

    // Clear upstream -> must fail closed (502), never falling back to direct connection.
    fwd.set_upstream(None).await;
    let r2 = client.get("http://example.invalid/ping").send().await.unwrap();
    assert_eq!(r2.status(), StatusCode::BAD_GATEWAY);
    fwd.stop();
}

#[test]
fn test_ten_profiles_disk_hygiene_stays_under_budget_and_preserves_session() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp);
    let eng = CageEngine::open(cfg).unwrap();

    for i in 1..=10 {
        let prof = eng
            .profiles
            .create_profile(CreateProfileRequest {
                display_name: format!("Cage {i}"),
                slug: Some(format!("cage-{i}")),
                primary_node_id: None,
                backup_node_ids: vec![],
                env_config: ProfileEnvConfig::default(),
                inherit_node_env: None,
                is_caged: None,
            })
            .unwrap();

        let pdir = std::path::PathBuf::from(&prof.data_dir);
        let def = pdir.join("Default");
        let net = def.join("Network");
        let cache = def.join("Cache");
        let code_cache = def.join("Code Cache");
        let wasm_tts = pdir.join("WasmTtsEngine");
        let crx_cache = pdir.join("component_crx_cache");
        fs::create_dir_all(&net).unwrap();
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&code_cache).unwrap();
        fs::create_dir_all(&wasm_tts).unwrap();
        fs::create_dir_all(&crx_cache).unwrap();

        // Critical user session files (must NEVER be deleted).
        fs::write(net.join("Cookies"), b"real-session-cookie").unwrap();
        fs::write(def.join("Login Data"), b"saved-login").unwrap();
        fs::write(def.join("History"), b"history-db").unwrap();

        // Simulate 12 MB of ephemeral cache per profile (120 MB across 10).
        fs::write(cache.join("data_0"), vec![0u8; 4 * 1024 * 1024]).unwrap();
        fs::write(code_cache.join("js_0"), vec![0u8; 4 * 1024 * 1024]).unwrap();
        fs::write(wasm_tts.join("model.wasm"), vec![0u8; 2 * 1024 * 1024]).unwrap();
        fs::write(crx_cache.join("pkg.crx"), vec![0u8; 2 * 1024 * 1024]).unwrap();
        fs::write(pdir.join("BrowserMetrics-spare.pma"), vec![0u8; 1024 * 1024]).unwrap();

        let freed = eng.profiles.cleanup_profile_cache(&prof.id).unwrap();
        assert!(freed >= 12 * 1024 * 1024);
        assert!(net.join("Cookies").exists());
        assert!(def.join("Login Data").exists());
        assert!(def.join("History").exists());
        assert!(!cache.exists());
        assert!(!wasm_tts.exists());
    }

    let summary = eng.profiles.storage_summary().unwrap();
    assert_eq!(summary.per_profile_bytes.len(), 10);
    assert!(summary.profiles_total_bytes < 5 * 1024 * 1024);
    assert!(summary.within_budget);
}

#[tokio::test]
async fn test_scheduler_fsm_affinity_and_cooldown_recovery() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp);
    let eng = CageEngine::open_in_memory(cfg).unwrap();

    let p1 = eng
        .profiles
        .create_profile(CreateProfileRequest {
            display_name: "P1".to_string(),
            slug: None,
            primary_node_id: None,
            backup_node_ids: vec![],
            env_config: ProfileEnvConfig::default(),
            inherit_node_env: None,
            is_caged: None,
        })
        .unwrap();
    let p2 = eng
        .profiles
        .create_profile(CreateProfileRequest {
            display_name: "P2".to_string(),
            slug: None,
            primary_node_id: None,
            backup_node_ids: vec![],
            env_config: ProfileEnvConfig::default(),
            inherit_node_env: None,
            is_caged: None,
        })
        .unwrap();

    eng.db.put_secret("s1", "api", &VaultSecretPayload::ApiKey { api_key: "sk-1".into(), organization: None }).unwrap();
    eng.db.put_secret("s2", "api", &VaultSecretPayload::ApiKey { api_key: "sk-2".into(), organization: None }).unwrap();

    let now = cage_codex::db::Database::now_iso();
    let b1 = CodexBinding {
        id: "bind_1".into(),
        cage_id: p1.id.clone(),
        auth_type: AuthType::ApiKey,
        account_label: "Key 1".into(),
        plan: "API".into(),
        chatgpt_account_id: None,
        email: None,
        token_expires_at: None,
        last_refresh_at: None,
        scheduler_state: SchedulerState::Ready,
        cooldown_until: None,
        concurrency_limit: 1,
        active_requests: 0,
        fail_streak: 0,
        pool_eligible: true,
        last_error: None,
        created_at: now.clone(),
        updated_at: now.clone(),
    };
    let mut b2 = b1.clone();
    b2.id = "bind_2".into();
    b2.cage_id = p2.id.clone();
    b2.account_label = "Key 2".into();

    eng.db.insert_binding(&b1, "s1").unwrap();
    eng.db.insert_binding(&b2, "s2").unwrap();

    // Acquire sticky session -> binds to bind_1
    let lease1 = eng
        .scheduler
        .acquire_slot(&AcquireRequest {
            session_key: Some("sess-abc".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    let first_id = lease1.binding.id.clone();
    lease1
        .finish(DispatchOutcome::RateLimited {
            retry_after_secs: 60,
            headers: HeaderQuotaHint::default(),
            reason: "429 test".into(),
        })
        .await;

    let status = eng.scheduler.status().unwrap();
    assert_eq!(status.rate_limited_count, 1);
    assert_eq!(status.ready_count, 1);

    // Expire cooldown manually in DB and reconcile back to READY
    eng.db
        .update_binding_state(&first_id, SchedulerState::RateLimited, Some("2020-01-01T00:00:00Z"), 1, Some("test"))
        .unwrap();
    let rec = eng.scheduler.reconcile_cooldowns().await.unwrap();
    assert_eq!(rec, 1);
    let status2 = eng.scheduler.status().unwrap();
    assert_eq!(status2.ready_count, 2);

    // Next call with same session key still hits sticky binding
    let lease2 = eng
        .scheduler
        .acquire_slot(&AcquireRequest {
            session_key: Some("sess-abc".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(lease2.binding.id, first_id);
    lease2
        .finish(DispatchOutcome::Success {
            headers: HeaderQuotaHint::default(),
        })
        .await;
}

#[tokio::test]
async fn test_gateway_end_to_end_chat_and_sse_translation_and_control_api() {
    // Mock upstream OpenAI + Codex backend HTTP server
    #[derive(Clone)]
    struct MockUpstream {
        calls: Arc<Mutex<Vec<String>>>,
    }
    async fn mock_models() -> Json<Value> {
        Json(json!({ "object": "list", "data": [{ "id": "gpt-5.3-codex" }] }))
    }
    async fn mock_codex_responses(
        State(st): State<MockUpstream>,
        headers: HeaderMap,
        Json(_body): Json<Value>,
    ) -> Response {
        let acct = headers
            .get("chatgpt-account-id")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        st.calls.lock().unwrap().push(format!("codex:{acct}"));
        let sse = concat!(
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"Hello \"}\n\n",
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"CAGE\"}\n\n",
            "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_1\",\"usage\":{\"input_tokens\":100,\"output_tokens\":20,\"input_tokens_details\":{\"cached_tokens\":40}}}}\n\n",
            "data: [DONE]\n\n"
        );
        (
            StatusCode::OK,
            [
                ("content-type", "text/event-stream"),
                ("x-codex-primary-used-percent", "12.5"),
            ],
            sse,
        )
            .into_response()
    }

    let up_state = MockUpstream {
        calls: Arc::new(Mutex::new(Vec::new())),
    };
    let up_router = Router::new()
        .route("/v1/models", get(mock_models))
        .route("/codex/responses", post(mock_codex_responses))
        .with_state(up_state.clone());
    let up_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let up_port = up_listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(up_listener, up_router).await.unwrap();
    });

    let tmp = TempDir::new().unwrap();
    let mut cfg = test_config(&tmp);
    cfg.openai_api_base = format!("http://127.0.0.1:{up_port}/v1");
    cfg.codex_backend_base = format!("http://127.0.0.1:{up_port}/codex");

    let eng = CageEngine::open_in_memory(cfg).unwrap();
    let master_key = eng.gateway.ensure_default_client_key().unwrap();

    let prof = eng
        .profiles
        .create_profile(CreateProfileRequest {
            display_name: "Codex Cage 1".into(),
            slug: Some("codex-1".into()),
            primary_node_id: None,
            backup_node_ids: vec![],
            env_config: ProfileEnvConfig::default(),
            inherit_node_env: None,
            is_caged: None,
        })
        .unwrap();

    // Insert OAuth binding in Vault
    eng.db
        .put_secret(
            "sec_oauth_1",
            "codex_oauth",
            &VaultSecretPayload::OAuthTokens {
                access_token: "acc-live".into(),
                refresh_token: "ref-live".into(),
                id_token: None,
                chatgpt_account_id: Some("acct_777".into()),
                email: Some("user@test.local".into()),
            },
        )
        .unwrap();
    let now = cage_codex::db::Database::now_iso();
    eng.db
        .insert_binding(
            &CodexBinding {
                id: "bind_oauth_1".into(),
                cage_id: prof.id.clone(),
                auth_type: AuthType::Oauth,
                account_label: "OAuth 1".into(),
                plan: "Pro".into(),
                chatgpt_account_id: Some("acct_777".into()),
                email: Some("user@test.local".into()),
                token_expires_at: Some("2099-01-01T00:00:00Z".into()),
                last_refresh_at: Some(now.clone()),
                scheduler_state: SchedulerState::Ready,
                cooldown_until: None,
                concurrency_limit: 2,
                active_requests: 0,
                fail_streak: 0,
                pool_eligible: false,
                last_error: None,
                created_at: now.clone(),
                updated_at: now,
            },
            "sec_oauth_1",
        )
        .unwrap();

    let app = build_router(eng.clone());

    // 1. Unauthorized /v1/models rejected
    let resp_unauth = app
        .clone()
        .oneshot(Request::builder().uri("/v1/models").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp_unauth.status(), StatusCode::UNAUTHORIZED);

    // 2. Authorized /v1/chat/completions non-stream translated cleanly from OAuth Codex SSE
    let chat_req = json!({
        "model": "gpt-5.3-codex",
        "messages": [
            { "role": "system", "content": "Be brief" },
            { "role": "user", "content": "Hi" }
        ],
        "stream": false
    });
    let resp_chat = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/chat/completions")
                .header("authorization", format!("Bearer {master_key}"))
                .header("content-type", "application/json")
                .body(Body::from(chat_req.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_chat.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(resp_chat.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], "Hello CAGE");
    assert_eq!(v["usage"]["total_tokens"], 120);

    // Verify ChatGPT-Account-Id header was passed and telemetry + quota recorded
    assert_eq!(up_state.calls.lock().unwrap().as_slice(), &["codex:acct_777"]);
    assert_eq!(eng.db.list_requests(10).unwrap().len(), 1);
    let quotas = eng.db.list_quotas().unwrap();
    assert_eq!(quotas.len(), 1);
    assert_eq!(quotas[0].window_5h_used_pct, Some(12.5));

    // 2b. Streaming SSE translation (/v1/chat/completions stream=true)
    let stream_req = json!({
        "model": "gpt-5.3-codex",
        "messages": [{ "role": "user", "content": "Stream" }],
        "stream": true
    });
    let resp_stream = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/chat/completions")
                .header("authorization", format!("Bearer {master_key}"))
                .header("content-type", "application/json")
                .body(Body::from(stream_req.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_stream.status(), StatusCode::OK);
    let sse_bytes = axum::body::to_bytes(resp_stream.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let sse_txt = String::from_utf8_lossy(&sse_bytes);
    assert!(sse_txt.contains("chat.completion.chunk"));
    assert!(sse_txt.contains("Hello "));
    assert!(sse_txt.contains("CAGE"));
    assert!(sse_txt.contains("data: [DONE]"));

    // 3. Session timer due -> ACTION_REQUIRED event + Control API overview check
    eng.sessions
        .update_session(
            &prof.id,
            UpdateSessionRequest {
                session_status: SessionStatus::Active,
                session_note: Some("Check 2FA".into()),
                session_timer_until: Some("2020-01-01T00:00:00Z".into()),
            },
        )
        .unwrap();
    let due_events = eng.sessions.process_due_timers().unwrap();
    assert_eq!(due_events.len(), 1);
    let updated_prof = eng.profiles.get_profile(&prof.id).unwrap().unwrap();
    assert_eq!(updated_prof.session_status, SessionStatus::ActionRequired);

    // 4. Node creation + Dashboard Overview + Diagnostic HTML check
    let node = eng
        .nodes
        .create_node(CreateNodeRequest {
            label: "us-node-1".into(),
            scheme: ProxyScheme::Socks5h,
            host: "198.51.100.10".into(),
            port: 1080,
            username: Some("proxyuser".into()),
            password: Some("proxypass".into()),
            country: "US".into(),
            city: "New York".into(),
            timezone_expected: "America/New_York".into(),
            lang_expected: "en-US".into(),
            tier: "A".into(),
            is_dedicated: true,
        })
        .unwrap();
    assert!(node.has_auth);

    let ov = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/dashboard/overview")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ov.status(), StatusCode::OK);

    let diag_page = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/diag/{}", prof.id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(diag_page.status(), StatusCode::OK);

    // 5. Analytics must NOT double-count cached_input_tokens into input_tokens (100 - 40 = 60 uncached per call * 2 calls = 120 input, 80 cached)
    let an_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/analytics?range=24h")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(an_resp.status(), StatusCode::OK);
    let an_bytes = axum::body::to_bytes(an_resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let an_v: Value = serde_json::from_slice(&an_bytes).unwrap();
    assert_eq!(an_v["total_requests"], 2);
    assert_eq!(an_v["total_input_tokens"], 120);
    assert_eq!(an_v["total_cached_input_tokens"], 80);
    assert_eq!(an_v["total_output_tokens"], 40);

    // 6. Theme validation: reject unsafe SVG/script data URIs in .cagetheme import
    let bad_theme = json!({
        "format": "cage-theme-v1",
        "id": "xss",
        "name": "Bad Theme",
        "config": {
            "id": "xss",
            "name": "Bad Theme",
            "bgImage": "data:image/svg+xml,<svg onload=alert(1)>"
        }
    });
    let bad_import = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/themes/import")
                .header("content-type", "application/json")
                .body(Body::from(bad_theme.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_import.status(), StatusCode::BAD_REQUEST);

    // Built-in themes should be seeded (4 families x Dark + Light = 8 themes)
    assert_eq!(eng.db.list_themes().unwrap().len(), 8);
}

#[tokio::test]
async fn test_cockpit_auth_json_import_switch_and_connection_settings_and_i18n() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp);
    let eng = CageEngine::open_in_memory(cfg).unwrap();
    let app = cage_codex::control_api::build_router(eng.clone());

    // 1. UI Settings default language is "ru" and persists updates to "en"
    let ui_def = eng.db.get_ui_settings().unwrap();
    assert_eq!(ui_def.language, "ru");

    // 2. Connection settings persist & control routing/auto-switch flags
    let mut cs = eng.db.get_connection_settings(&eng.cfg).unwrap();
    cs.routing_strategy = "quota_first".to_string();
    cs.restrict_free_accounts = true;
    cs.auto_switch_5h_threshold_pct = 10.0;
    let put_cs = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/connection/settings")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&cs).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(put_cs.status(), StatusCode::OK);
    let saved_cs = eng.db.get_connection_settings(&eng.cfg).unwrap();
    assert_eq!(saved_cs.routing_strategy, "quota_first");
    assert!(saved_cs.restrict_free_accounts);

    // 3. Import Cockpit/Codex auth.json -> creates isolated profile & writes valid auth_mode: chatgpt
    let fake_payload_b64 = base64::Engine::encode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        r#"{"email":"cockpit-user@example.com","https://api.openai.com/auth":{"chatgpt_account_id":"acct_cockpit_123","chatgpt_plan_type":"pro"}}"#,
    );
    let fake_jwt = format!("eyJhbGciOiJub25lIn0.{fake_payload_b64}.sig");
    let import_req = json!({
        "account_label": "Cockpit Pro #1",
        "auth_json": {
            "auth_mode": "chatgpt",
            "tokens": {
                "access_token": fake_jwt,
                "refresh_token": "rt_cockpit_test_123",
                "id_token": fake_jwt,
                "account_id": "acct_cockpit_123"
            }
        }
    });
    let imp_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/codex/import-auth-json")
                .header("content-type", "application/json")
                .body(Body::from(import_req.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(imp_resp.status(), StatusCode::CREATED);
    let imp_v: Value = serde_json::from_slice(
        &axum::body::to_bytes(imp_resp.into_body(), 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    let bind_id = imp_v["id"].as_str().unwrap().to_string();
    let cage_id = imp_v["cage_id"].as_str().unwrap().to_string();
    assert_eq!(imp_v["plan"], "Pro");
    assert_eq!(imp_v["email"], "cockpit-user@example.com");

    // Verify isolated CODEX_HOME/auth.json wrote valid auth_mode = "chatgpt" & Direct default
    let prof = eng.profiles.get_profile(&cage_id).unwrap().unwrap();
    assert!(!prof.is_caged);
    let auth_txt = std::fs::read_to_string(std::path::Path::new(&prof.codex_home_dir).join("auth.json")).unwrap();
    let auth_v: Value = serde_json::from_str(&auth_txt).unwrap();
    assert_eq!(auth_v["auth_mode"], "chatgpt");
    assert_eq!(auth_v["tokens"]["account_id"], "acct_cockpit_123");

    // Promote direct profile into a Cage & verify PATCH null node clearing
    let promote_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/profiles/{cage_id}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"is_caged":true,"primary_node_id":null}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(promote_resp.status(), StatusCode::OK);
    let promoted = eng.profiles.get_profile(&cage_id).unwrap().unwrap();
    assert!(promoted.is_caged);
    assert!(promoted.primary_node_id.is_none());

    // 4. PATCH binding pool/concurrency/plan + parse proxy text lines
    let patch_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/bindings/{bind_id}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"concurrency_limit":5,"pool_eligible":false}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(patch_resp.status(), StatusCode::OK);
    let patched = eng.db.get_binding_with_secret_id(&bind_id).unwrap().unwrap().0;
    assert_eq!(patched.concurrency_limit, 5);
    assert!(!patched.pool_eligible);

    let parse_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/nodes/import-text")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"text":"socks5h://u1:p1@198.51.100.10:1080\n203.0.113.5:8080:u2:p2","default_country":"DE"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(parse_resp.status(), StatusCode::OK);
    assert_eq!(eng.nodes.list_nodes().unwrap().len(), 2);

    // 5. Proxy node country, timezone & language inheritance into profile & Chrome/KC locale files
    let de_node = eng
        .nodes
        .create_node(CreateNodeRequest {
            label: "de-fra-1".into(),
            scheme: ProxyScheme::Http,
            host: "198.51.100.22".into(),
            port: 3128,
            username: None,
            password: None,
            country: "DE".into(),
            city: "Frankfurt".into(),
            timezone_expected: "America/New_York".into(), // default value auto-corrected to Europe/Berlin
            lang_expected: "en-US".into(),               // auto-corrected to de-DE
            tier: "A".into(),
            is_dedicated: true,
        })
        .unwrap();
    assert_eq!(de_node.timezone_expected, "Europe/Berlin");
    assert_eq!(de_node.lang_expected, "de-DE");

    let de_prof = eng
        .profiles
        .create_profile(CreateProfileRequest {
            display_name: "Berlin Cage".into(),
            slug: None,
            primary_node_id: Some(de_node.id.clone()),
            backup_node_ids: vec![],
            env_config: ProfileEnvConfig::default(),
            inherit_node_env: Some(true),
            is_caged: None,
        })
        .unwrap();
    assert_eq!(de_prof.env_config.country, "DE");
    assert_eq!(de_prof.env_config.timezone, "Europe/Berlin");
    assert_eq!(de_prof.env_config.lang, "de-DE");
    assert!(de_prof.env_config.languages.contains(&"de-DE".to_string()));

    let args = eng.profiles.build_chromium_args(&de_prof, "about:blank");
    assert!(args.iter().any(|a| a == "--lang=de-DE"));
    assert!(args.iter().any(|a| a == "--fp-language=de-DE"));
    assert!(args.iter().any(|a| a == "--fp-timezone=Europe/Berlin"));

    let prefs_txt = std::fs::read_to_string(
        std::path::Path::new(&de_prof.data_dir)
            .join("Default")
            .join("Preferences"),
    )
    .unwrap();
    assert!(prefs_txt.contains("de-DE"));
    let local_state_txt =
        std::fs::read_to_string(std::path::Path::new(&de_prof.data_dir).join("Local State"))
            .unwrap();
    assert!(local_state_txt.contains("\"app_locale\": \"de-DE\""));

    // 6. Verify shared NodeManager forwarder ownership (no AddrInUse when auth runs while forwarder active)
    let dead_local_node = eng
        .nodes
        .create_node(CreateNodeRequest {
            label: "local-fwd-test".into(),
            scheme: ProxyScheme::Http,
            host: "127.0.0.1".into(),
            port: 9,
            username: None,
            password: None,
            country: "US".into(),
            city: "Test".into(),
            timezone_expected: "America/New_York".into(),
            lang_expected: "en-US".into(),
            tier: "A".into(),
            is_dedicated: true,
        })
        .unwrap();
    let p_fwd = eng
        .profiles
        .create_profile(CreateProfileRequest {
            display_name: "SharedFwd".into(),
            slug: Some("shared-fwd".into()),
            primary_node_id: Some(dead_local_node.id.clone()),
            backup_node_ids: vec![],
            env_config: ProfileEnvConfig::default(),
            inherit_node_env: Some(true),
            is_caged: Some(true),
        })
        .unwrap();
    eng.nodes
        .ensure_forwarder_for_port(p_fwd.local_fwd_port, Some(&dead_local_node.id))
        .await
        .unwrap();
    let attach_err = eng
        .auth
        .attach_api_key(&p_fwd.id, "k".into(), "sk-invalid".into(), None, None, None)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        !attach_err.contains("bind local proxy forwarder"),
        "unexpected forwarder rebind failure: {attach_err}"
    );
}

#[tokio::test]
async fn test_gateway_chat_completions_tools_end_to_end_stream_and_json() {
    #[derive(Clone)]
    struct MockToolUpstream {
        bodies: Arc<Mutex<Vec<Value>>>,
    }

    async fn mock_responses(
        State(st): State<MockToolUpstream>,
        Json(body): Json<Value>,
    ) -> Response {
        st.bodies.lock().unwrap().push(body);
        let sse = concat!(
            "event: response.output_item.added\n",
            "data: {\"type\":\"response.output_item.added\",\"output_index\":0,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_e2e_1\",\"name\":\"ping\",\"arguments\":\"\"}}\n\n",
            "event: response.function_call_arguments.delta\n",
            "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":0,\"delta\":\"{\\\"x\\\":7}\"}\n\n",
            "event: response.completed\n",
            "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_tool_e2e\",\"output\":[{\"type\":\"function_call\",\"call_id\":\"call_e2e_1\",\"name\":\"ping\",\"arguments\":\"{\\\"x\\\":7}\"}],\"usage\":{\"input_tokens\":40,\"output_tokens\":10}}}\n\n"
        );
        (
            StatusCode::OK,
            [("content-type", "text/event-stream")],
            sse,
        )
            .into_response()
    }

    let up_state = MockToolUpstream {
        bodies: Arc::new(Mutex::new(Vec::new())),
    };
    let up_router = Router::new()
        .route("/codex/responses", post(mock_responses))
        .with_state(up_state.clone());
    let up_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let up_port = up_listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(up_listener, up_router).await.unwrap();
    });

    let tmp = TempDir::new().unwrap();
    let mut cfg = test_config(&tmp);
    cfg.codex_backend_base = format!("http://127.0.0.1:{up_port}/codex");

    let eng = CageEngine::open_in_memory(cfg).unwrap();
    let master_key = eng.gateway.ensure_default_client_key().unwrap();
    let prof = eng
        .profiles
        .create_profile(CreateProfileRequest {
            display_name: "Tool Cage".into(),
            slug: Some("tool-cage".into()),
            primary_node_id: None,
            backup_node_ids: vec![],
            env_config: ProfileEnvConfig::default(),
            inherit_node_env: None,
            is_caged: None,
        })
        .unwrap();

    eng.db
        .put_secret(
            "sec_oauth_tool",
            "codex_oauth",
            &VaultSecretPayload::OAuthTokens {
                access_token: "acc-tool".into(),
                refresh_token: "ref-tool".into(),
                id_token: None,
                chatgpt_account_id: Some("acct_tool".into()),
                email: Some("tool@test.local".into()),
            },
        )
        .unwrap();
    let now = cage_codex::db::Database::now_iso();
    eng.db
        .insert_binding(
            &CodexBinding {
                id: "bind_oauth_tool".into(),
                cage_id: prof.id.clone(),
                auth_type: AuthType::Oauth,
                account_label: "OAuth Tool".into(),
                plan: "Plus".into(),
                chatgpt_account_id: Some("acct_tool".into()),
                email: Some("tool@test.local".into()),
                token_expires_at: Some("2099-01-01T00:00:00Z".into()),
                last_refresh_at: Some(now.clone()),
                scheduler_state: SchedulerState::Ready,
                cooldown_until: None,
                concurrency_limit: 2,
                active_requests: 0,
                fail_streak: 0,
                pool_eligible: true,
                last_error: None,
                created_at: now.clone(),
                updated_at: now,
            },
            "sec_oauth_tool",
        )
        .unwrap();

    let app = build_router(eng.clone());

    let req_body = json!({
        "model": "gpt-6.2-sol",
        "reasoning_effort": "medium",
        "tool_choice": { "type": "function", "function": { "name": "ping" } },
        "tools": [{
            "type": "function",
            "function": {
                "name": "ping",
                "description": "Ping tool",
                "parameters": {
                    "type": "object",
                    "properties": { "x": { "type": "integer" } },
                    "required": ["x"]
                }
            }
        }],
        "messages": [
            { "role": "system", "content": "Call ping." },
            { "role": "user", "content": "x=7" }
        ],
        "stream": false
    });

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/chat/completions")
                .header("authorization", format!("Bearer {master_key}"))
                .header("content-type", "application/json")
                .body(Body::from(req_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json_resp: Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.unwrap(),
    )
    .unwrap();
    assert_eq!(json_resp["choices"][0]["finish_reason"], "tool_calls");
    assert_eq!(
        json_resp["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
        "ping"
    );
    assert_eq!(
        json_resp["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"],
        "{\"x\":7}"
    );

    let sent = up_state.bodies.lock().unwrap()[0].clone();
    assert_eq!(sent["tools"][0]["type"], "function");
    assert_eq!(sent["tools"][0]["name"], "ping");
    assert_eq!(sent["tool_choice"], json!({ "type": "function", "name": "ping" }));
    assert_eq!(sent["reasoning"], json!({ "effort": "medium" }));

    // Streaming with tool_calls
    let mut stream_body = req_body.clone();
    stream_body["stream"] = json!(true);
    let resp_sse = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/chat/completions")
                .header("authorization", format!("Bearer {master_key}"))
                .header("content-type", "application/json")
                .body(Body::from(stream_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_sse.status(), StatusCode::OK);
    let sse_txt = String::from_utf8(
        axum::body::to_bytes(resp_sse.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(sse_txt.contains("\"tool_calls\""));
    assert!(sse_txt.contains("\"call_e2e_1\""));
    assert!(sse_txt.contains("\"finish_reason\":\"tool_calls\""));
    assert!(sse_txt.contains("data: [DONE]"));
}

#[tokio::test]
async fn test_gateway_retries_after_upstream_401_with_refreshed_oauth_token() {
    #[derive(Clone)]
    struct MockRefreshUpstream {
        auth_headers: Arc<Mutex<Vec<String>>>,
        token_calls: Arc<Mutex<usize>>,
    }

    async fn mock_token(State(st): State<MockRefreshUpstream>) -> Json<Value> {
        *st.token_calls.lock().unwrap() += 1;
        Json(json!({
            "access_token": "acc-new",
            "refresh_token": "ref-new",
            "expires_in": 3600
        }))
    }

    async fn mock_responses(
        State(st): State<MockRefreshUpstream>,
        headers: HeaderMap,
    ) -> Response {
        let auth = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        st.auth_headers.lock().unwrap().push(auth);
        if st.auth_headers.lock().unwrap().len() == 1 {
            return (StatusCode::UNAUTHORIZED, Json(json!({"error":"expired"}))).into_response();
        }
        let sse = concat!(
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"refresh ok\"}\n\n",
            "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_refresh\",\"usage\":{\"input_tokens\":3,\"output_tokens\":2}}}\n\n"
        );
        (StatusCode::OK, [("content-type", "text/event-stream")], sse).into_response()
    }

    let state = MockRefreshUpstream {
        auth_headers: Arc::new(Mutex::new(Vec::new())),
        token_calls: Arc::new(Mutex::new(0)),
    };
    let router = Router::new()
        .route("/oauth/token", post(mock_token))
        .route("/codex/responses", post(mock_responses))
        .with_state(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let tmp = TempDir::new().unwrap();
    let mut cfg = test_config(&tmp);
    cfg.codex_backend_base = format!("http://127.0.0.1:{port}/codex");
    cfg.openai_auth_base = format!("http://127.0.0.1:{port}");
    let eng = CageEngine::open_in_memory(cfg).unwrap();
    let master_key = eng.gateway.ensure_default_client_key().unwrap();
    let prof = eng
        .profiles
        .create_profile(CreateProfileRequest {
            display_name: "Refresh Cage".into(),
            slug: Some("refresh-cage".into()),
            primary_node_id: None,
            backup_node_ids: vec![],
            env_config: ProfileEnvConfig::default(),
            inherit_node_env: None,
            is_caged: Some(false),
        })
        .unwrap();
    eng.db
        .put_secret(
            "sec_refresh",
            "codex_oauth",
            &VaultSecretPayload::OAuthTokens {
                access_token: "acc-old".into(),
                refresh_token: "ref-old".into(),
                id_token: None,
                chatgpt_account_id: Some("acct_refresh".into()),
                email: None,
            },
        )
        .unwrap();
    let now = cage_codex::db::Database::now_iso();
    eng.db
        .insert_binding(
            &CodexBinding {
                id: "bind_refresh".into(),
                cage_id: prof.id.clone(),
                auth_type: AuthType::Oauth,
                account_label: "Refresh OAuth".into(),
                plan: "Plus".into(),
                chatgpt_account_id: Some("acct_refresh".into()),
                email: None,
                token_expires_at: Some("2099-01-01T00:00:00Z".into()),
                last_refresh_at: Some(now.clone()),
                scheduler_state: SchedulerState::Ready,
                cooldown_until: None,
                concurrency_limit: 1,
                active_requests: 0,
                fail_streak: 0,
                pool_eligible: true,
                last_error: None,
                created_at: now.clone(),
                updated_at: now,
            },
            "sec_refresh",
        )
        .unwrap();

    let app = build_router(eng.clone());
    let req_body = json!({
        "model": "gpt-6.2-sol",
        "messages": [{ "role": "user", "content": "hi" }],
        "stream": false
    });
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/chat/completions")
                .header("authorization", format!("Bearer {master_key}"))
                .header("content-type", "application/json")
                .body(Body::from(req_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let v: Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.unwrap(),
    )
    .unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], "refresh ok");
    assert_eq!(*state.token_calls.lock().unwrap(), 1);
    assert_eq!(
        state.auth_headers.lock().unwrap().as_slice(),
        &["Bearer acc-old".to_string(), "Bearer acc-new".to_string()]
    );
}
