use anyhow::{Context, Result};
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use bytes::Bytes;
use chrono::{Duration as ChronoDuration, Utc};
use futures_util::StreamExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

use crate::codex_auth::CodexAuthManager;
use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{AuthType, GatewayClient, RequestRecord, VaultSecretPayload};
use crate::node_manager::NodeManager;
use crate::redact::redact_secrets;
use crate::scheduler::{AcquireRequest, DispatchOutcome, HeaderQuotaHint, ResourceScheduler};

#[path = "gateway_chat.rs"]
mod chat;
use chat::{ChatStream, SseFrames, chat_completions_to_codex_responses, responses_json_to_chat_json, sse_json};

const GATEWAY_MASTER_KEY_ID: &str = "sec_gateway_master";

/// Central CAGE API Gateway serving unified `/v1/models`, `/v1/responses`,
/// and `/v1/chat/completions` over isolated per-cage proxy clients.
#[derive(Clone)]
pub struct ApiGateway {
    db: Database,
    cfg: AppConfig,
    nodes: NodeManager,
    auth: CodexAuthManager,
    scheduler: ResourceScheduler,
    clients: Arc<RwLock<HashMap<(String, u16), reqwest::Client>>>,
    turn_states: Arc<RwLock<HashMap<(String, String), (String, Instant)>>>,
}

impl ApiGateway {
    pub fn new(
        db: Database,
        cfg: AppConfig,
        nodes: NodeManager,
        auth: CodexAuthManager,
        scheduler: ResourceScheduler,
    ) -> Self {
        Self {
            db,
            cfg,
            nodes,
            auth,
            scheduler,
            clients: Arc::new(RwLock::new(HashMap::new())),
            turn_states: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    async fn get_turn_state(&self, binding_id: &str, session_id: &str) -> Option<String> {
        let map = self.turn_states.read().await;
        map.get(&(binding_id.to_string(), session_id.to_string()))
            .and_then(|(val, ts)| {
                if ts.elapsed() <= std::time::Duration::from_secs(3600) {
                    Some(val.clone())
                } else {
                    None
                }
            })
    }

    async fn set_turn_state(&self, binding_id: &str, session_id: &str, value: String) {
        let mut map = self.turn_states.write().await;
        if map.len() >= 2048 {
            let cutoff = std::time::Duration::from_secs(3600);
            map.retain(|_, (_, ts)| ts.elapsed() <= cutoff);
            if map.len() >= 2048 {
                map.clear();
            }
        }
        map.insert(
            (binding_id.to_string(), session_id.to_string()),
            (value, Instant::now()),
        );
    }

    /// Provision or load the default local client key stored inside the DPAPI Vault.
    pub fn ensure_default_client_key(&self) -> Result<String> {
        if let Some(VaultSecretPayload::GatewayMasterKey { key }) =
            self.db.get_secret(GATEWAY_MASTER_KEY_ID)?
        {
            return Ok(key);
        }
        let raw_key = format!("sk-cage-{}", Uuid::new_v4().simple());
        self.db.put_secret(
            GATEWAY_MASTER_KEY_ID,
            "gateway_master",
            &VaultSecretPayload::GatewayMasterKey {
                key: raw_key.clone(),
            },
        )?;
        self.register_client("local-default", &raw_key, Vec::new())?;
        Ok(raw_key)
    }

    /// Register a gateway API client (hashes key with SHA-256 before storing in SQLite).
    pub fn register_client(
        &self,
        name: &str,
        raw_key: &str,
        allowed_binding_ids: Vec<String>,
    ) -> Result<GatewayClient> {
        let key_hash = hash_bearer_key(raw_key);
        let prefix = raw_key.chars().take(12).collect::<String>();
        let client = GatewayClient {
            id: format!("gcli_{}", Uuid::new_v4().simple()),
            name: name.to_string(),
            key_prefix: prefix,
            allowed_binding_ids,
            enabled: true,
            created_at: Database::now_iso(),
            last_used_at: None,
        };
        self.db.insert_gateway_client(&client, &key_hash)?;
        Ok(client)
    }

    /// Authenticate incoming `Authorization: Bearer <key>` header.
    pub fn authenticate_bearer(&self, headers: &HeaderMap) -> Result<GatewayClient, (StatusCode, String)> {
        let auth_hdr = headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or((StatusCode::UNAUTHORIZED, "missing Authorization: Bearer header".to_string()))?;

        let token = auth_hdr
            .strip_prefix("Bearer ")
            .or_else(|| auth_hdr.strip_prefix("bearer "))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or((StatusCode::UNAUTHORIZED, "invalid Bearer token format".to_string()))?;

        let hash = hash_bearer_key(token);
        let client = self
            .db
            .find_gateway_client_by_hash(&hash)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .ok_or((StatusCode::UNAUTHORIZED, "unknown gateway API key".to_string()))?;

        if !client.enabled {
            return Err((StatusCode::FORBIDDEN, "gateway client disabled".to_string()));
        }
        Ok(client)
    }

    async fn http_client_for_cage(&self, cage_id: &str) -> Result<reqwest::Client> {
        let prof = self
            .db
            .get_profile(cage_id)?
            .with_context(|| format!("cage not found: {cage_id}"))?;

        let has_node = prof.primary_node_id.is_some() || prof.active_node_id.is_some();
        if prof.env_config.strict_fail_closed && has_node {
            if let Some(ref nid) = prof.active_node_id {
                if let Some((node, _)) = self.db.get_node(nid)? {
                    if node.status == crate::models::NodeStatus::Dead {
                        anyhow::bail!(
                            "strict fail-closed: assigned node {} is DEAD (direct fallback disabled)",
                            node.label
                        );
                    }
                }
            }
        }
        let conn_cfg = self
            .db
            .get_connection_settings(&self.cfg)
            .unwrap_or_else(|_| crate::models::ConnectionSettings::from_app_config(&self.cfg));
        let fwd_port = if has_node { prof.local_fwd_port } else { 0 };
        if has_node {
            self.nodes
                .ensure_forwarder_for_port(prof.local_fwd_port, prof.active_node_id.as_deref())
                .await?;
        }

        let use_global = fwd_port == 0 && conn_cfg.global_proxy_enabled && !conn_cfg.global_proxy_url.trim().is_empty();
        let key = (prof.id.clone(), fwd_port);
        if !use_global {
            if let Some(existing) = self.clients.read().await.get(&key) {
                return Ok(existing.clone());
            }
        }

        let mut builder = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(conn_cfg.connect_timeout_secs.max(2)))
            .read_timeout(std::time::Duration::from_secs(conn_cfg.request_timeout_secs.max(300)));
        if fwd_port != 0 {
            builder = builder.proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{fwd_port}"))?);
        } else if use_global {
            let mut pxy = reqwest::Proxy::all(conn_cfg.global_proxy_url.trim())?;
            if !conn_cfg.no_proxy_hosts.trim().is_empty() {
                pxy = pxy.no_proxy(reqwest::NoProxy::from_string(conn_cfg.no_proxy_hosts.trim()));
            }
            builder = builder.proxy(pxy);
        }
        let client = builder.build()?;
        if !use_global {
            self.clients.write().await.insert(key, client.clone());
        }
        Ok(client)
    }
}

pub async fn handle_v1_models(
    State(gw): State<ApiGateway>,
    headers: HeaderMap,
) -> Response {
    if let Err((code, msg)) = gw.authenticate_bearer(&headers) {
        return json_error(code, &msg);
    }

    let models = json!({
        "object": "list",
        "data": [
            { "id": "gpt-6.2-astra", "object": "model", "owned_by": "openai" },
            { "id": "gpt-6.2-sol", "object": "model", "owned_by": "openai" },
            { "id": "gpt-6.1-sol", "object": "model", "owned_by": "openai" },
            { "id": "gpt-6-astra", "object": "model", "owned_by": "openai" },
            { "id": "gpt-6-luna", "object": "model", "owned_by": "openai" },
            { "id": "gpt-6-sol", "object": "model", "owned_by": "openai" },
            { "id": "gpt-5.3-codex", "object": "model", "owned_by": "openai" },
            { "id": "gpt-5.2-codex", "object": "model", "owned_by": "openai" },
            { "id": "gpt-5.1-codex-max", "object": "model", "owned_by": "openai" },
            { "id": "gpt-5-codex", "object": "model", "owned_by": "openai" },
            { "id": "gpt-5.1", "object": "model", "owned_by": "openai" },
            { "id": "gpt-4.1", "object": "model", "owned_by": "openai" },
            { "id": "o3", "object": "model", "owned_by": "openai" },
            { "id": "o4-mini", "object": "model", "owned_by": "openai" }
        ]
    });
    (StatusCode::OK, Json(models)).into_response()
}

pub async fn handle_v1_responses(
    State(gw): State<ApiGateway>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    dispatch_unified(gw, headers, body, EndpointKind::Responses).await
}

pub async fn handle_v1_chat_completions(
    State(gw): State<ApiGateway>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    dispatch_unified(gw, headers, body, EndpointKind::ChatCompletions).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EndpointKind {
    Responses,
    ChatCompletions,
}

impl EndpointKind {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Responses => "/v1/responses",
            Self::ChatCompletions => "/v1/chat/completions",
        }
    }
}

async fn dispatch_unified(
    gw: ApiGateway,
    headers: HeaderMap,
    body: Value,
    kind: EndpointKind,
) -> Response {
    let client = match gw.authenticate_bearer(&headers) {
        Ok(c) => c,
        Err((code, msg)) => return json_error(code, &msg),
    };

    let trace_id = format!("tr_{}", Uuid::new_v4().simple());
    let model = body
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("gpt-5.3-codex")
        .to_string();
    let wants_stream = body.get("stream").and_then(|v| v.as_bool()).unwrap_or(false);

    let pinned_binding_id = headers
        .get("x-cage-binding")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let pinned_cage_id = headers
        .get("x-cage-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let (session_key, upstream_session_id) = resolve_session_identity(&headers, &body, &model);

    let mut excluded: Vec<String> = Vec::new();
    let max_attempts = if pinned_binding_id.is_some() || pinned_cage_id.is_some() {
        1
    } else {
        5
    };

    for attempt in 0..max_attempts {
        let req = AcquireRequest {
            pinned_binding_id: pinned_binding_id.clone(),
            pinned_cage_id: pinned_cage_id.clone(),
            session_key: session_key.clone(),
            allowed_binding_ids: client.allowed_binding_ids.clone(),
            exclude_binding_ids: excluded.clone(),
        };

        let lease = match gw.scheduler.acquire_slot(&req).await {
            Ok(l) => l,
            Err(e) => {
                let msg = redact_secrets(&e.to_string());
                record_req(&gw, &trace_id, &client.id, None, None, None, &model, kind, wants_stream, 503, UsageSummary::default(), None, None, None, 0, Some(&msg));
                return json_error(StatusCode::SERVICE_UNAVAILABLE, &msg);
            }
        };

        let binding_id = lease.binding.id.clone();
        let cage_id = lease.binding.cage_id.clone();
        let node_id = gw
            .db
            .get_profile(&cage_id)
            .ok()
            .flatten()
            .and_then(|p| p.active_node_id);

        let t0 = Instant::now();
        let (binding, secret) = match gw.auth.get_usable_secret(&binding_id).await {
            Ok(pair) => pair,
            Err(e) => {
                let msg = redact_secrets(&e.to_string());
                lease
                    .finish(DispatchOutcome::AuthRequired {
                        reason: msg.clone(),
                    })
                    .await;
                excluded.push(binding_id.clone());
                if attempt + 1 < max_attempts {
                    continue;
                }
                record_req(&gw, &trace_id, &client.id, Some(&binding_id), Some(&cage_id), node_id.as_deref(), &model, kind, wants_stream, 401, UsageSummary::default(), None, None, None, t0.elapsed().as_millis() as i64, Some("auth_error"));
                return json_error(StatusCode::UNAUTHORIZED, &msg);
            }
        };

        let http_client = match gw.http_client_for_cage(&cage_id).await {
            Ok(c) => c,
            Err(e) => {
                let msg = redact_secrets(&e.to_string());
                lease
                    .finish(DispatchOutcome::Offline {
                        reason: msg.clone(),
                    })
                    .await;
                excluded.push(binding_id.clone());
                if attempt + 1 < max_attempts {
                    continue;
                }
                record_req(&gw, &trace_id, &client.id, Some(&binding_id), Some(&cage_id), node_id.as_deref(), &model, kind, wants_stream, 502, UsageSummary::default(), None, None, None, t0.elapsed().as_millis() as i64, Some("proxy_error"));
                return json_error(StatusCode::BAD_GATEWAY, &msg);
            }
        };

        let conn_cfg = gw
            .db
            .get_connection_settings(&gw.cfg)
            .unwrap_or_else(|_| crate::models::ConnectionSettings::from_app_config(&gw.cfg));
        let (target_url, mut upstream_payload, mut extra_headers) = match (&binding.auth_type, kind) {
            (AuthType::ApiKey, EndpointKind::Responses) => (
                format!("{}/responses", conn_cfg.openai_api_base.trim_end_matches('/')),
                body.clone(),
                vec![],
            ),
            (AuthType::ApiKey, EndpointKind::ChatCompletions) => (
                format!("{}/chat/completions", conn_cfg.openai_api_base.trim_end_matches('/')),
                body.clone(),
                vec![],
            ),
            (AuthType::Oauth, EndpointKind::Responses) => {
                let mut payload = body.clone();
                normalize_codex_responses_payload(&mut payload);
                let mut hdrs = Vec::new();
                if let VaultSecretPayload::OAuthTokens {
                    chatgpt_account_id: Some(ref acct),
                    ..
                } = secret
                {
                    hdrs.push(("ChatGPT-Account-Id".to_string(), acct.clone()));
                }
                (
                    format!("{}/responses", conn_cfg.codex_backend_base.trim_end_matches('/')),
                    payload,
                    hdrs,
                )
            }
            (AuthType::Oauth, EndpointKind::ChatCompletions) => {
                let payload = chat_completions_to_codex_responses(&body);
                let mut hdrs = Vec::new();
                if let VaultSecretPayload::OAuthTokens {
                    chatgpt_account_id: Some(ref acct),
                    ..
                } = secret
                {
                    hdrs.push(("ChatGPT-Account-Id".to_string(), acct.clone()));
                }
                (
                    format!("{}/responses", conn_cfg.codex_backend_base.trim_end_matches('/')),
                    payload,
                    hdrs,
                )
            }
        };

        normalize_prompt_cache_key_field(&mut upstream_payload);
        if let Some(ref sid) = upstream_session_id {
            if binding.auth_type == AuthType::Oauth || kind == EndpointKind::Responses {
                if let Some(obj) = upstream_payload.as_object_mut() {
                    let has_pck = obj
                        .get("prompt_cache_key")
                        .and_then(|v| v.as_str())
                        .is_some_and(|s| !s.trim().is_empty());
                    if !has_pck {
                        obj.insert(
                            "prompt_cache_key".to_string(),
                            json!(bound_prompt_cache_key(sid)),
                        );
                    }
                }
            }
        }
        if binding.auth_type == AuthType::Oauth {
            let cached_ts = match upstream_session_id.as_deref() {
                Some(sid) if !headers.contains_key("x-codex-turn-state") => {
                    gw.get_turn_state(&binding_id, sid).await
                }
                _ => None,
            };
            append_codex_sticky_headers(
                &headers,
                upstream_session_id.as_deref(),
                cached_ts.as_deref(),
                &mut extra_headers,
            );
            let has_client_request_id = extra_headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("x-client-request-id"));
            if !has_client_request_id {
                extra_headers.push(("x-client-request-id".to_string(), trace_id.clone()));
            }
        }

        let mut req_builder = http_client.post(&target_url).json(&upstream_payload);
        match &secret {
            VaultSecretPayload::ApiKey { api_key, organization } => {
                req_builder = req_builder.bearer_auth(api_key);
                if let Some(org) = organization {
                    if !org.trim().is_empty() {
                        req_builder = req_builder.header("OpenAI-Organization", org);
                    }
                }
            }
            VaultSecretPayload::OAuthTokens { access_token, .. } => {
                req_builder = req_builder.bearer_auth(access_token);
            }
            _ => {}
        }
        let has_accept_header = extra_headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("accept"));
        if (binding.auth_type == AuthType::Oauth || wants_stream) && !has_accept_header {
            req_builder = req_builder.header(axum::http::header::ACCEPT, "text/event-stream");
        }
        for (k, v) in &extra_headers {
            req_builder = req_builder.header(k, v);
        }

        let upstream_resp = match req_builder.send().await {
            Ok(r) => r,
            Err(e) => {
                let msg = redact_secrets(&e.to_string());
                lease
                    .finish(DispatchOutcome::TransientError {
                        reason: msg.clone(),
                    })
                    .await;
                excluded.push(binding_id.clone());
                if attempt + 1 < max_attempts {
                    continue;
                }
                record_req(&gw, &trace_id, &client.id, Some(&binding_id), Some(&cage_id), node_id.as_deref(), &model, kind, wants_stream, 502, UsageSummary::default(), None, None, None, t0.elapsed().as_millis() as i64, Some("upstream_connect_error"));
                return json_error(StatusCode::BAD_GATEWAY, &msg);
            }
        };

        let status = upstream_resp.status();
        let q_hint = parse_quota_headers(upstream_resp.headers());
        let upstream_turn_state = upstream_resp
            .headers()
            .get("x-codex-turn-state")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        if status.is_success() {
            if let (Some(ts), Some(sid)) = (
                upstream_turn_state.as_ref(),
                upstream_session_id.as_deref(),
            ) {
                gw.set_turn_state(&binding_id, sid, ts.clone()).await;
            }
        }

        if status.as_u16() == 401 {
            // Try one single-flight refresh on OAuth, otherwise mark AUTH_REQUIRED.
            if binding.auth_type == AuthType::Oauth && gw.auth.refresh_oauth_binding(&binding_id).await.is_ok() {
                lease
                    .finish(DispatchOutcome::Success {
                        headers: q_hint,
                    })
                    .await;
                if attempt + 1 < max_attempts {
                    continue;
                }
            } else {
                lease
                    .finish(DispatchOutcome::AuthRequired {
                        reason: "upstream returned 401 Unauthorized".to_string(),
                    })
                    .await;
            }
            excluded.push(binding_id.clone());
            if attempt + 1 < max_attempts {
                continue;
            }
            record_req(&gw, &trace_id, &client.id, Some(&binding_id), Some(&cage_id), node_id.as_deref(), &model, kind, wants_stream, 401, UsageSummary::default(), None, None, None, t0.elapsed().as_millis() as i64, Some("unauthorized"));
            return json_error(StatusCode::UNAUTHORIZED, "upstream authentication failed");
        }

        if status.as_u16() == 429 {
            let retry_secs = upstream_resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(60);
            let txt = upstream_resp.text().await.unwrap_or_default();
            lease
                .finish(DispatchOutcome::RateLimited {
                    retry_after_secs: retry_secs,
                    headers: q_hint,
                    reason: format!("429 rate limited ({}s)", retry_secs),
                })
                .await;
            excluded.push(binding_id.clone());
            if attempt + 1 < max_attempts {
                continue;
            }
            record_req(&gw, &trace_id, &client.id, Some(&binding_id), Some(&cage_id), node_id.as_deref(), &model, kind, wants_stream, 429, UsageSummary::default(), None, None, None, t0.elapsed().as_millis() as i64, Some("rate_limited"));
            return (
                StatusCode::TOO_MANY_REQUESTS,
                [(axum::http::header::CONTENT_TYPE, "application/json")],
                txt,
            )
                .into_response();
        }

        if !status.is_success() {
            let code_num = status.as_u16();
            let err_body = upstream_resp.text().await.unwrap_or_default();
            let safe_err = redact_secrets(&err_body);
            let outcome = if code_num >= 500 {
                DispatchOutcome::TransientError {
                    reason: format!("upstream HTTP {code_num}"),
                }
            } else {
                DispatchOutcome::Success { headers: q_hint }
            };
            lease.finish(outcome).await;
            if code_num >= 500 && attempt + 1 < max_attempts {
                excluded.push(binding_id.clone());
                continue;
            }
            record_req(&gw, &trace_id, &client.id, Some(&binding_id), Some(&cage_id), node_id.as_deref(), &model, kind, wants_stream, code_num, UsageSummary::default(), None, None, None, t0.elapsed().as_millis() as i64, Some("upstream_error"));
            return (
                StatusCode::from_u16(code_num).unwrap_or(StatusCode::BAD_GATEWAY),
                [(axum::http::header::CONTENT_TYPE, "application/json")],
                safe_err,
            )
                .into_response();
        }

        // Successful 2xx response. Handle streaming SSE vs JSON aggregation.
        let upstream_ct_sse = upstream_resp
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_ascii_lowercase().contains("text/event-stream"))
            .unwrap_or(false);
        let upstream_is_sse = upstream_ct_sse;

        let translate_to_chat = binding.auth_type == AuthType::Oauth && kind == EndpointKind::ChatCompletions;
        if wants_stream && upstream_is_sse {
            let include_usage = body.pointer("/stream_options/include_usage").and_then(Value::as_bool).unwrap_or(false);
            let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(32);

            let gw_c = gw.clone();
            let trace_c = trace_id.clone();
            let cid_c = client.id.clone();
            let bid_c = binding_id.clone();
            let cage_c = cage_id.clone();
            let node_c = node_id.clone();
            let model_c = model.clone();

            tokio::spawn(async move {
                let mut byte_stream = upstream_resp.bytes_stream();
                let mut ttft: Option<i64> = None;
                let mut usage = UsageSummary::default();
                let mut frames = SseFrames::default();
                let mut chat = ChatStream::new(&model_c, &trace_c, include_usage);
                let mut stream_failed = false;
                loop {
                    let item = tokio::select! {
                        _ = tx.closed() => break,
                        item = byte_stream.next() => match item { Some(item) => item, None => break },
                    };
                    match item {
                        Ok(chunk) => {
                            if ttft.is_none() { ttft = Some(t0.elapsed().as_millis() as i64); }
                            let mut translated = Vec::new();
                            frames.push(&chunk, |frame| {
                                extract_usage_from_sse_text(frame, &mut usage);
                                if translate_to_chat { translated.extend(chat.frame(frame)); }
                            });
                            if translate_to_chat {
                                for chunk in translated { if tx.send(Ok(Bytes::from(chunk))).await.is_err() { break; } }
                                if chat.ended { break; }
                            } else if tx.send(Ok(chunk)).await.is_err() { break; }
                        }
                        Err(e) => {
                            stream_failed = true;
                            let _ = tx.send(Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, e.to_string()))).await;
                            break;
                        }
                    }
                }
                if tx.is_closed() && (translate_to_chat && !chat.ended) {
                    // A cancelled downstream request releases its lease without penalizing the binding.
                    return;
                }
                if !stream_failed && !tx.is_closed() {
                    let mut tail = Vec::new();
                    frames.finish(|frame| {
                        extract_usage_from_sse_text(frame, &mut usage);
                        if translate_to_chat { tail.extend(chat.frame(frame)); }
                    });
                    for chunk in tail { let _ = tx.send(Ok(Bytes::from(chunk))).await; }
                    if translate_to_chat {
                        if !chat.ended {
                            let _ = tx.send(Ok(Bytes::from(ChatStream::error_frame("Upstream Responses stream ended without a terminal event")))).await;
                        }
                        let _ = tx.send(Ok(Bytes::from_static(b"data: [DONE]\n\n"))).await;
                    }
                }
                stream_failed |= translate_to_chat && (chat.failed || !chat.ended);

                let (act_cost, est_cost) = compute_costs(&binding.auth_type, &model_c, &usage);
                let outcome = if stream_failed {
                    DispatchOutcome::TransientError { reason: "upstream stream failed".into() }
                } else { DispatchOutcome::Success { headers: q_hint } };
                lease.finish(outcome).await;
                record_req(
                    &gw_c,
                    &trace_c,
                    &cid_c,
                    Some(&bid_c),
                    Some(&cage_c),
                    node_c.as_deref(),
                    &model_c,
                    kind,
                    true,
                    200,
                    usage,
                    act_cost,
                    est_cost,
                    ttft,
                    t0.elapsed().as_millis() as i64,
                    if stream_failed { Some("stream_error") } else { None },
                );
            });

            let stream = ReceiverStream::new(rx);
            let mut resp = Response::new(Body::from_stream(stream));
            resp.headers_mut().insert(
                axum::http::header::CONTENT_TYPE,
                HeaderValue::from_static("text/event-stream; charset=utf-8"),
            );
            resp.headers_mut().insert(
                axum::http::header::CACHE_CONTROL,
                HeaderValue::from_static("no-cache"),
            );
            attach_turn_state_header(&mut resp, upstream_turn_state.as_deref());
            return resp;
        }

        // Non-streaming response (or OAuth SSE collected into single JSON when stream=false).
        let raw_bytes = match upstream_resp.bytes().await {
            Ok(b) => b,
            Err(e) => {
                let msg = redact_secrets(&e.to_string());
                lease
                    .finish(DispatchOutcome::TransientError {
                        reason: msg.clone(),
                    })
                    .await;
                excluded.push(binding_id.clone());
                if attempt + 1 < max_attempts {
                    continue;
                }
                record_req(&gw, &trace_id, &client.id, Some(&binding_id), Some(&cage_id), node_id.as_deref(), &model, kind, wants_stream, 502, UsageSummary::default(), None, None, None, t0.elapsed().as_millis() as i64, Some("upstream_read_error"));
                return json_error(StatusCode::BAD_GATEWAY, &msg);
            }
        };

        let raw_str = String::from_utf8_lossy(&raw_bytes);
        let mut usage = UsageSummary::default();

        let looks_like_sse = upstream_is_sse
            || raw_str.contains("\ndata:")
            || raw_str.starts_with("event:")
            || raw_str.starts_with("data:");

        let upstream_is_responses = binding.auth_type == AuthType::Oauth || kind == EndpointKind::Responses;
        let final_json_bytes = if looks_like_sse && upstream_is_responses {
            let Some(assembled) = chat::assemble_sse_into_json(&raw_str, kind, &model, &trace_id) else {
                let reason = "upstream Responses stream failed or ended without a terminal event";
                lease.finish(DispatchOutcome::TransientError { reason: reason.into() }).await;
                excluded.push(binding_id.clone());
                if attempt + 1 < max_attempts {
                    continue;
                }
                record_req(&gw, &trace_id, &client.id, Some(&binding_id), Some(&cage_id), node_id.as_deref(), &model, kind, wants_stream, 502, usage, None, None, None, t0.elapsed().as_millis() as i64, Some("upstream_stream_error"));
                return json_error(StatusCode::BAD_GATEWAY, reason);
            };
            extract_usage_from_sse_text(&raw_str, &mut usage);
            extract_usage_from_json(&assembled, &mut usage);
            serde_json::to_vec(&assembled).unwrap_or_else(|_| raw_bytes.to_vec())
        } else {
            if let Ok(v) = serde_json::from_slice::<Value>(&raw_bytes) {
                extract_usage_from_json(&v, &mut usage);
                if binding.auth_type == AuthType::Oauth && kind == EndpointKind::ChatCompletions {
                    let chat_v = responses_json_to_chat_json(&v, &model, &trace_id);
                    serde_json::to_vec(&chat_v).unwrap_or_else(|_| raw_bytes.to_vec())
                } else {
                    raw_bytes.to_vec()
                }
            } else {
                raw_bytes.to_vec()
            }
        };

        let (act_cost, est_cost) = compute_costs(&binding.auth_type, &model, &usage);
        lease
            .finish(DispatchOutcome::Success { headers: q_hint })
            .await;
        record_req(
            &gw,
            &trace_id,
            &client.id,
            Some(&binding_id),
            Some(&cage_id),
            node_id.as_deref(),
            &model,
            kind,
            wants_stream,
            200,
            usage,
            act_cost,
            est_cost,
            Some(t0.elapsed().as_millis() as i64),
            t0.elapsed().as_millis() as i64,
            None,
        );

        let mut resp = (
            StatusCode::OK,
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            final_json_bytes,
        )
            .into_response();
        attach_turn_state_header(&mut resp, upstream_turn_state.as_deref());
        return resp;
    }

    json_error(StatusCode::BAD_GATEWAY, "exhausted retry attempts")
}

#[derive(Debug, Default, Clone, Copy)]
struct UsageSummary {
    prompt_tokens: Option<i64>,
    completion_tokens: Option<i64>,
    cached_input_tokens: Option<i64>,
}

fn compute_costs(auth_type: &AuthType, model: &str, u: &UsageSummary) -> (Option<f64>, Option<f64>) {
    let raw_in = u.prompt_tokens.unwrap_or(0).max(0) as f64;
    let cached = u.cached_input_tokens.unwrap_or(0).max(0) as f64;
    let uncached_in = (raw_in - cached).max(0.0);
    let out = u.completion_tokens.unwrap_or(0).max(0) as f64;
    if raw_in == 0.0 && out == 0.0 {
        return (None, None);
    }
    let (in_per_m, cached_per_m, out_per_m) = if model.contains("mini") || model.contains("nano") {
        (0.40, 0.10, 1.60)
    } else if model.contains("o3") || model.contains("pro") {
        (2.00, 0.50, 8.00)
    } else {
        (1.50, 0.38, 6.00)
    };
    let est = (uncached_in * in_per_m + cached * cached_per_m + out * out_per_m) / 1_000_000.0;
    match auth_type {
        AuthType::ApiKey => (Some(est), None),
        AuthType::Oauth => (None, Some(est)),
    }
}

#[allow(clippy::too_many_arguments)]
fn record_req(
    gw: &ApiGateway,
    trace_id: &str,
    client_id: &str,
    binding_id: Option<&str>,
    cage_id: Option<&str>,
    node_id: Option<&str>,
    model: &str,
    kind: EndpointKind,
    stream: bool,
    status_code: u16,
    usage: UsageSummary,
    cost_usd_actual: Option<f64>,
    cost_usd_estimated: Option<f64>,
    latency_ttft_ms: Option<i64>,
    duration_ms: i64,
    error_category: Option<&str>,
) {
    let rec = RequestRecord {
        id: format!("req_{}", Uuid::new_v4().simple()),
        trace_id: trace_id.to_string(),
        client_id: Some(client_id.to_string()),
        binding_id: binding_id.map(ToString::to_string),
        cage_id: cage_id.map(ToString::to_string),
        node_id: node_id.map(ToString::to_string),
        model: model.to_string(),
        endpoint: kind.as_str().to_string(),
        stream,
        status_code,
        prompt_tokens: usage.prompt_tokens,
        completion_tokens: usage.completion_tokens,
        cached_input_tokens: usage.cached_input_tokens,
        cost_usd_actual,
        cost_usd_estimated,
        latency_ttft_ms,
        duration_ms,
        error_category: error_category.map(ToString::to_string),
        created_at: Database::now_iso(),
    };
    let _ = gw.db.insert_request(&rec);
}

fn json_error(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(json!({
            "error": {
                "message": message,
                "type": "cage_gateway_error",
                "code": status.as_u16()
            }
        })),
    )
        .into_response()
}

pub fn hash_bearer_key(raw: &str) -> String {
    let mut h = Sha256::new();
    h.update(raw.as_bytes());
    hex::encode(h.finalize())
}

pub fn bound_prompt_cache_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() <= 64 {
        return trimmed.to_string();
    }
    let mut h = Sha256::new();
    h.update(trimmed.as_bytes());
    let digest = hex::encode(h.finalize());
    format!("pck_{}", &digest[..24])
}

fn normalize_prompt_cache_key_field(payload: &mut Value) {
    let Some(obj) = payload.as_object_mut() else {
        return;
    };
    let Some(raw) = obj.get("prompt_cache_key").and_then(|v| v.as_str()) else {
        return;
    };
    let bounded = bound_prompt_cache_key(raw);
    if bounded.is_empty() {
        obj.remove("prompt_cache_key");
    } else {
        obj.insert("prompt_cache_key".to_string(), json!(bounded));
    }
}

fn normalize_codex_responses_payload(payload: &mut Value) {
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("stream".to_string(), json!(true));
        obj.insert("store".to_string(), json!(false));
        if !obj.contains_key("instructions") {
            obj.insert("instructions".to_string(), json!(""));
        }
        if let Some(Value::String(s)) = obj.get("input").cloned() {
            obj.insert(
                "input".to_string(),
                json!([{ "type": "message", "role": "user", "content": [{ "type": "input_text", "text": s }] }]),
            );
        }
    }
    normalize_prompt_cache_key_field(payload);
}

fn extract_usage_from_sse_text(text: &str, usage: &mut UsageSummary) {
    let mut frames = SseFrames::default();
    let mut extract = |frame: &str| {
        if let Some(v) = sse_json(frame) {
            if let Some(response) = v.get("response") {
                extract_usage_from_json(response, usage);
            } else {
                extract_usage_from_json(&v, usage);
            }
        }
    };
    frames.push(text.as_bytes(), &mut extract);
    frames.finish(extract);
}

fn extract_usage_from_json(v: &Value, usage: &mut UsageSummary) {
    if let Some(p) = v
        .pointer("/usage/prompt_tokens")
        .or_else(|| v.pointer("/usage/input_tokens"))
        .and_then(|x| x.as_i64())
    {
        usage.prompt_tokens = Some(p);
    }
    if let Some(c) = v
        .pointer("/usage/completion_tokens")
        .or_else(|| v.pointer("/usage/output_tokens"))
        .and_then(|x| x.as_i64())
    {
        usage.completion_tokens = Some(c);
    }
    if let Some(cached) = v
        .pointer("/usage/input_tokens_details/cached_tokens")
        .or_else(|| v.pointer("/usage/prompt_tokens_details/cached_tokens"))
        .or_else(|| v.pointer("/usage/cached_tokens"))
        .and_then(|x| x.as_i64())
    {
        usage.cached_input_tokens = Some(cached);
    }
}

fn parse_quota_headers(hdrs: &HeaderMap) -> HeaderQuotaHint {
    let parse_i64 = |name: &str| -> Option<i64> {
        hdrs.get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<i64>().ok())
    };
    let parse_f64 = |name: &str| -> Option<f64> {
        hdrs.get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<f64>().ok())
    };
    let reset_iso = |name: &str| -> Option<String> {
        hdrs.get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<i64>().ok())
            .map(|secs| (Utc::now() + ChronoDuration::seconds(secs.max(0))).to_rfc3339())
    };

    HeaderQuotaHint {
        rpm_remaining: parse_i64("x-ratelimit-remaining-requests"),
        tpm_remaining: parse_i64("x-ratelimit-remaining-tokens"),
        rpm_limit: parse_i64("x-ratelimit-limit-requests"),
        tpm_limit: parse_i64("x-ratelimit-limit-tokens"),
        window_5h_used_pct: parse_f64("x-codex-primary-used-percent"),
        window_5h_reset_at: reset_iso("x-codex-primary-reset-after-seconds"),
        window_7d_used_pct: parse_f64("x-codex-secondary-used-percent"),
        window_7d_reset_at: reset_iso("x-codex-secondary-reset-after-seconds"),
    }
}

fn header_non_empty(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

pub fn resolve_session_identity(
    headers: &HeaderMap,
    body: &Value,
    model: &str,
) -> (Option<String>, Option<String>) {
    if let Some(s) = header_non_empty(headers, "x-cage-session") {
        return (Some(format!("hdr:{s}")), Some(s));
    }
    for hdr_name in ["session_id", "x-session-id", "conversation_id", "x-conversation-id"] {
        if let Some(s) = header_non_empty(headers, hdr_name) {
            return (Some(format!("hdr:{s}")), Some(s));
        }
    }
    if let Some(pck) = body
        .get("prompt_cache_key")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return (Some(format!("pck:{pck}")), Some(pck.to_string()));
    }
    if let Some(prev) = body
        .get("previous_response_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return (Some(format!("resp:{prev}")), Some(prev.to_string()));
    }
    if let Some(conv) = body
        .get("conversation")
        .and_then(|v| v.as_str())
        .or_else(|| body.pointer("/metadata/session_id").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return (Some(format!("conv:{conv}")), Some(conv.to_string()));
    }
    if let Some(uuid) = derive_conversation_uuid(body, model) {
        return (Some(format!("conv:{uuid}")), Some(uuid));
    }
    (None, None)
}

fn append_text_value(v: &Value, out: &mut String) {
    match v {
        Value::String(s) => {
            if !out.is_empty() && !s.is_empty() {
                out.push('\n');
            }
            out.push_str(s);
        }
        Value::Array(arr) => {
            for item in arr {
                append_text_value(item, out);
            }
        }
        Value::Object(obj) => {
            if let Some(t) = obj.get("text").or_else(|| obj.get("content")) {
                append_text_value(t, out);
            }
        }
        _ => {}
    }
}

fn stable_system_prompt_prefix(system_prompt: &str) -> String {
    let filtered = system_prompt
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            !trimmed.starts_with("Today's date")
                && !trimmed.starts_with("Current time")
                && !trimmed.starts_with("Current date")
        })
        .collect::<Vec<_>>()
        .join("\n");
    filtered
        .trim_end()
        .chars()
        .take(1024)
        .collect()
}

pub fn derive_conversation_uuid(body: &Value, model: &str) -> Option<String> {
    let mut sys_parts = Vec::new();
    if let Some(inst) = body.get("instructions").and_then(|v| v.as_str()) {
        if !inst.trim().is_empty() {
            sys_parts.push(inst.trim().to_string());
        }
    }

    let mut first_user = String::new();
    if let Some(msgs) = body.get("messages").and_then(|v| v.as_array()) {
        for msg in msgs {
            let role = msg.get("role").and_then(|v| v.as_str()).unwrap_or("user");
            if role == "system" || role == "developer" {
                let mut s = String::new();
                if let Some(c) = msg.get("content") {
                    append_text_value(c, &mut s);
                }
                if !s.trim().is_empty() {
                    sys_parts.push(s.trim().to_string());
                }
            } else if first_user.is_empty() {
                first_user.push_str(role);
                first_user.push(':');
                if let Some(c) = msg.get("content") {
                    append_text_value(c, &mut first_user);
                }
            }
        }
    } else if let Some(input_str) = body.get("input").and_then(|v| v.as_str()) {
        first_user.push_str("user:");
        first_user.push_str(input_str);
    } else if let Some(items) = body.get("input").and_then(|v| v.as_array()) {
        for item in items {
            let role = item.get("role").and_then(|v| v.as_str()).unwrap_or("");
            if role == "system" || role == "developer" {
                let mut s = String::new();
                append_text_value(item, &mut s);
                if !s.trim().is_empty() {
                    sys_parts.push(s.trim().to_string());
                }
            } else if first_user.is_empty() && !role.is_empty() {
                first_user.push_str(role);
                first_user.push(':');
                append_text_value(item, &mut first_user);
            }
        }
        if first_user.is_empty() {
            if let Some(first) = items.first() {
                append_text_value(first, &mut first_user);
            }
        }
    }

    if sys_parts.is_empty() && first_user.trim().is_empty() {
        return None;
    }

    let first_user = first_user.trim();
    let system_joined = sys_parts.join("\n\n");
    let system_for_hash = if first_user.is_empty() {
        system_joined
    } else {
        stable_system_prompt_prefix(&system_joined)
    };

    let mut h = Sha256::new();
    h.update(model.trim().as_bytes());
    h.update(b"\x00sys\x00");
    h.update(system_for_hash.as_bytes());
    h.update(b"\x00u0\x00");
    h.update(first_user.as_bytes());
    let d = h.finalize();

    // Format deterministic UUID-v4-shaped cache/session identifier from SHA-256 prefix.
    let b6 = (d[6] & 0x0f) | 0x40;
    let b8 = (d[8] & 0x3f) | 0x80;
    Some(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        d[0], d[1], d[2], d[3],
        d[4], d[5],
        b6, d[7],
        b8, d[9],
        d[10], d[11], d[12], d[13], d[14], d[15]
    ))
}

fn append_codex_sticky_headers(
    incoming: &HeaderMap,
    fallback_session_id: Option<&str>,
    cached_turn_state: Option<&str>,
    extra_headers: &mut Vec<(String, String)>,
) {
    let mut has_session_id = false;
    let mut has_turn_state = false;
    for name in [
        "session_id",
        "x-session-id",
        "conversation_id",
        "x-conversation-id",
        "x-cage-session",
        "x-codex-turn-state",
        "x-codex-beta-features",
        "x-codex-turn-metadata",
        "x-client-request-id",
        "openai-beta",
        "originator",
    ] {
        if let Some(v) = header_non_empty(incoming, name) {
            if name == "session_id" {
                has_session_id = true;
            } else if name == "x-codex-turn-state" {
                has_turn_state = true;
            }
            extra_headers.push((name.to_string(), v));
        }
    }
    if !has_session_id {
        if let Some(sid) = fallback_session_id {
            extra_headers.push(("session_id".to_string(), sid.to_string()));
        }
    }
    if !has_turn_state {
        if let Some(ts) = cached_turn_state {
            extra_headers.push(("x-codex-turn-state".to_string(), ts.to_string()));
        }
    }
}

fn attach_turn_state_header(resp: &mut Response, turn_state: Option<&str>) {
    if let Some(ts) = turn_state {
        if let Ok(hv) = HeaderValue::from_str(ts) {
            resp.headers_mut().insert("x-codex-turn-state", hv);
        }
    }
}
