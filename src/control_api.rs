use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower_http::cors::{Any, CorsLayer};
use uuid::Uuid;

use crate::CageEngine;
use crate::models::{
    AppEvent, BatchImportAccountsRequest, ConnectionSettings, CreateNodeRequest,
    CreateProfileRequest, ImportAuthJsonRequest, ProxyScheme, SchedulerState, StoredTheme,
    UiSettings, UpdateBindingConfigRequest, UpdateProfileRequest, UpdateSessionRequest,
};
use crate::gateway::{
    handle_v1_chat_completions, handle_v1_models, handle_v1_responses,
};
use crate::themes::validate_cagetheme_bundle;
use crate::updater::UpdateUpdaterConfigRequest;
use std::path::PathBuf;

mod embedded_frontend {
    include!(concat!(env!("OUT_DIR"), "/embedded_frontend.rs"));
}

#[derive(Debug, Deserialize)]
pub struct DiagQuery {
    pub cage_id: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct LimitQuery {
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct AnalyticsQuery {
    pub range: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TelemetryQuery {
    pub window_secs: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertThemeBody {
    pub id: String,
    pub name: String,
    pub config: Value,
}

#[derive(Debug, Deserialize)]
pub struct DeleteProfileQuery {
    pub purge_disk: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct OpenUrlBody {
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginUrlBody {
    pub url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StartOAuthBody {
    pub account_label: Option<String>,
    pub pool_eligible: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct AttachApiKeyBody {
    pub account_label: String,
    pub api_key: String,
    pub organization: Option<String>,
    pub concurrency_limit: Option<u32>,
    pub pool_eligible: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateBindingStateBody {
    pub scheduler_state: SchedulerState,
    pub cooldown_until: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateGatewayClientBody {
    pub name: String,
    #[serde(default)]
    pub allowed_binding_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportNodesBody {
    pub nodes: Vec<ImportNodeEntry>,
}

#[derive(Debug, Deserialize)]
pub struct ImportNodesTextBody {
    pub text: String,
    pub default_country: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportLocalCliBody {
    pub cage_id: Option<String>,
    pub node_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CheckQuotaBody {
    pub refresh: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ImportNodeEntry {
    pub label: String,
    pub host: String,
    pub port: u16,
    #[serde(default = "default_http_scheme")]
    pub scheme: String,
    pub user: Option<String>,
    pub pass: Option<String>,
    #[serde(rename = "countryCode", default = "default_us")]
    pub country_code: String,
    #[serde(default)]
    pub city: String,
    #[serde(default = "default_tier")]
    pub tier: String,
}

#[derive(Debug, Serialize)]
struct ApiError {
    error: String,
}

/// Build the unified Axum HTTP/WebSocket router serving Control API, Dashboard, Diagnostics,
/// and the CAGE API Gateway (`/v1/*`).
pub fn build_router(engine: CageEngine) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    // Allow large multimodal vision payloads (base64 screenshots, multi-image reviews) on /v1/*.
    let gw_router = Router::new()
        .route("/v1/models", get(handle_v1_models))
        .route("/v1/responses", post(handle_v1_responses))
        .route("/v1/chat/completions", post(handle_v1_chat_completions))
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .with_state(engine.gateway.clone());

    Router::new()
        .route("/", get(serve_dashboard_html))
        .route("/assets/{*path}", get(serve_frontend_asset))
        .route("/health", get(health_check))
        .route("/diag/{cage_id}", get(serve_diag_page))
        .route("/ws/events", get(ws_events))
        .route("/api/dashboard/overview", get(dashboard_overview))
        .route("/api/analytics", get(get_analytics))
        .route("/api/telemetry/live", get(get_live_telemetry))
        .route("/api/themes", get(list_themes).post(save_theme))
        .route("/api/themes/import", post(import_theme))
        .route("/api/themes/{id}", delete(delete_theme))
        .route("/api/themes/{id}/export", get(export_theme))
        .route("/api/ui/settings", get(get_ui_settings).put(save_ui_settings))
        .route(
            "/api/connection/settings",
            get(get_connection_settings).put(save_connection_settings),
        )
        .route("/api/system/storage", get(system_storage))
        .route("/api/system/updates", get(get_update_status))
        .route("/api/system/updates/config", put(save_update_config))
        .route("/api/system/updates/check", post(check_updates))
        .route("/api/system/updates/install", post(install_update))
        .route("/api/scheduler/status", get(scheduler_status))
        .route("/api/quotas", get(list_quotas))
        .route("/api/requests", get(list_requests))
        .route("/api/events", get(list_events))
        .route("/api/nodes", get(list_nodes).post(create_node))
        .route("/api/nodes/probe-all", post(probe_all_nodes))
        .route("/api/nodes/import-json", post(import_nodes_json))
        .route("/api/nodes/import-text", post(import_nodes_text))
        .route("/api/nodes/{id}", get(get_node).delete(delete_node))
        .route("/api/nodes/{id}/probe", post(probe_node))
        .route("/api/profiles", get(list_profiles).post(create_profile))
        .route(
            "/api/profiles/{id}",
            get(get_profile).patch(update_profile).delete(delete_profile),
        )
        .route("/api/profiles/{id}/launch", post(launch_profile))
        .route("/api/profiles/{id}/stop", post(stop_profile))
        .route("/api/profiles/{id}/open-url", post(open_url_profile))
        .route("/api/profiles/{id}/cleanup-cache", post(cleanup_profile_cache))
        .route("/api/profiles/{id}/codex-env", get(get_profile_codex_env))
        .route("/api/profiles/{id}/diagnostics", post(run_profile_diagnostics))
        .route("/api/diagnostics", get(list_diagnostics))
        .route("/api/profiles/{id}/session/login", post(open_session_login))
        .route("/api/profiles/{id}/session", put(update_session))
        .route("/api/profiles/{id}/codex/oauth/start", post(start_codex_oauth))
        .route("/api/codex/oauth/direct/start", post(start_direct_codex_oauth))
        .route("/api/codex/oauth/{flow_id}", get(get_oauth_status))
        .route("/api/profiles/{id}/codex/api-key", post(attach_codex_api_key))
        .route("/api/codex/local-cli", get(get_local_cli_status))
        .route("/api/codex/import-local-cli", post(import_local_cli_auth))
        .route("/api/codex/import-auth-json", post(import_auth_json))
        .route("/api/codex/batch-import", post(batch_import_accounts))
        .route("/api/codex/export-accounts", get(export_accounts_summary))
        .route("/api/bindings", get(list_bindings))
        .route("/api/bindings/check-all-quotas", post(check_all_quotas))
        .route(
            "/api/bindings/{id}",
            axum::routing::patch(update_binding_config).delete(delete_binding),
        )
        .route("/api/bindings/{id}/refresh", post(refresh_binding))
        .route("/api/bindings/{id}/state", put(update_binding_state))
        .route("/api/bindings/{id}/activate-cli", post(activate_binding_cli))
        .route("/api/bindings/{id}/check-quota", post(check_binding_quota))
        .route("/api/bindings/{id}/wakeup", post(wakeup_binding))
        .route("/api/gateway/clients", get(list_gateway_clients).post(create_gateway_client))
        .route("/api/gateway/master-key", get(get_gateway_master_key))
        .with_state(engine)
        .merge(gw_router)
        .layer(cors)
}

async fn health_check() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "cage-codex" }))
}

async fn serve_diag_page(
    State(eng): State<CageEngine>,
    Path(cage_id): Path<String>,
) -> Response {
    match eng.profiles.get_profile(&cage_id) {
        Ok(Some(prof)) => {
            let latest = eng
                .db
                .list_diagnostics(Some(&prof.id), 1)
                .ok()
                .and_then(|mut v| v.pop());
            Html(eng.diagnostics.render_diagnostic_html(&prof, latest.as_ref())).into_response()
        }
        Ok(None) => err_resp(StatusCode::NOT_FOUND, "profile not found"),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn ws_events(State(eng): State<CageEngine>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| handle_ws_events(eng, socket))
}

async fn handle_ws_events(eng: CageEngine, mut socket: WebSocket) {
    let mut rx = eng.event_tx.subscribe();
    if let Ok(recent) = eng.db.list_events(25) {
        let init = json!({ "type": "snapshot", "events": recent });
        let _ = socket.send(Message::Text(init.to_string().into())).await;
    }
    while let Ok(ev) = rx.recv().await {
        let msg = json!({ "type": "event", "event": ev });
        if socket.send(Message::Text(msg.to_string().into())).await.is_err() {
            break;
        }
    }
}

async fn dashboard_overview(State(eng): State<CageEngine>) -> Response {
    let profiles = eng.profiles.list_profiles().unwrap_or_default();
    let nodes = eng.nodes.list_nodes().unwrap_or_default();
    let bindings = eng.db.list_bindings().unwrap_or_default();
    let quotas = eng.db.list_quotas().unwrap_or_default();
    let diagnostics = eng.db.list_diagnostics(None, 25).unwrap_or_default();
    let requests = eng.db.list_requests(50).unwrap_or_default();
    let events = eng.db.list_events(50).unwrap_or_default();
    let scheduler = eng.scheduler.status().ok();
    let storage = eng.profiles.storage_summary().ok();
    let forwarders = eng.nodes.forwarder_metrics().await;

    (
        StatusCode::OK,
        Json(json!({
            "profiles": profiles,
            "nodes": nodes,
            "bindings": bindings,
            "quotas": quotas,
            "diagnostics": diagnostics,
            "requests": requests,
            "events": events,
            "scheduler": scheduler,
            "storage": storage,
            "forwarders": forwarders,
        })),
    )
        .into_response()
}

async fn system_storage(State(eng): State<CageEngine>) -> Response {
    match eng.profiles.storage_summary() {
        Ok(s) => (StatusCode::OK, Json(s)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn get_update_status(State(eng): State<CageEngine>) -> Response {
    (StatusCode::OK, Json(eng.updater.status())).into_response()
}

async fn save_update_config(
    State(eng): State<CageEngine>,
    Json(req): Json<UpdateUpdaterConfigRequest>,
) -> Response {
    match eng.updater.update_config(req) {
        Ok(cfg) => (StatusCode::OK, Json(cfg)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn check_updates(State(eng): State<CageEngine>) -> Response {
    match eng.updater.check_for_updates().await {
        Ok(snap) => (StatusCode::OK, Json(snap)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_GATEWAY, &e.to_string()),
    }
}

async fn install_update(State(eng): State<CageEngine>) -> Response {
    let cur = eng.updater.status();
    if cur.state == "downloading" || cur.state == "installing" {
        return (StatusCode::CONFLICT, Json(cur)).into_response();
    }
    let _ = eng.db.insert_event(&AppEvent {
        id: format!("ev_{}", Uuid::new_v4().simple()),
        level: "INFO".to_string(),
        module: "updater".to_string(),
        cage_id: None,
        binding_id: None,
        message: "Started GitHub patch download & installation".to_string(),
        created_at: crate::db::Database::now_iso(),
    });
    let updater = eng.updater.clone();
    let exit_cb = eng.exit_callback();
    tokio::spawn(async move {
        if let Err(err) = updater.download_and_install(exit_cb).await {
            tracing::error!("GitHub patch install failed: {err:#}");
        }
    });
    (StatusCode::ACCEPTED, Json(eng.updater.status())).into_response()
}

async fn scheduler_status(State(eng): State<CageEngine>) -> Response {
    match eng.scheduler.status() {
        Ok(s) => (StatusCode::OK, Json(s)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn list_quotas(State(eng): State<CageEngine>) -> Response {
    match eng.db.list_quotas() {
        Ok(q) => (StatusCode::OK, Json(q)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn list_requests(State(eng): State<CageEngine>, Query(q): Query<LimitQuery>) -> Response {
    let lim = q.limit.unwrap_or(100).min(500);
    match eng.db.list_requests(lim) {
        Ok(r) => (StatusCode::OK, Json(r)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn list_events(State(eng): State<CageEngine>, Query(q): Query<LimitQuery>) -> Response {
    let lim = q.limit.unwrap_or(100).min(500);
    match eng.db.list_events(lim) {
        Ok(r) => (StatusCode::OK, Json(r)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn list_nodes(State(eng): State<CageEngine>) -> Response {
    match eng.nodes.list_nodes() {
        Ok(n) => (StatusCode::OK, Json(n)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn create_node(State(eng): State<CageEngine>, Json(req): Json<CreateNodeRequest>) -> Response {
    match eng.nodes.create_node(req) {
        Ok(n) => (StatusCode::CREATED, Json(n)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn import_nodes_json(
    State(eng): State<CageEngine>,
    Json(body): Json<ImportNodesBody>,
) -> Response {
    let mut created = Vec::new();
    let mut skipped = 0usize;
    for entry in body.nodes {
        let Some(scheme) = ProxyScheme::parse(&entry.scheme) else {
            skipped += 1;
            continue;
        };
        let (tz, lang) = region_defaults(&entry.country_code);
        let req = CreateNodeRequest {
            label: entry.label,
            scheme,
            host: entry.host,
            port: entry.port,
            username: entry.user,
            password: entry.pass,
            country: entry.country_code,
            city: entry.city,
            timezone_expected: tz.to_string(),
            lang_expected: lang.to_string(),
            tier: entry.tier,
            is_dedicated: true,
        };
        match eng.nodes.create_node(req) {
            Ok(n) => created.push(n),
            Err(_) => skipped += 1,
        }
    }
    (
        StatusCode::OK,
        Json(json!({ "imported": created.len(), "skipped": skipped, "nodes": created })),
    )
        .into_response()
}

async fn get_node(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.nodes.get_node(&id) {
        Ok(Some(n)) => (StatusCode::OK, Json(n)).into_response(),
        Ok(None) => err_resp(StatusCode::NOT_FOUND, "node not found"),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn delete_node(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.nodes.delete_node(&id) {
        Ok(true) => (StatusCode::OK, Json(json!({ "deleted": true }))).into_response(),
        Ok(false) => err_resp(StatusCode::NOT_FOUND, "node not found"),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn probe_node(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.nodes.probe_node(&id).await {
        Ok(n) => (StatusCode::OK, Json(n)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn probe_all_nodes(State(eng): State<CageEngine>) -> Response {
    match eng.nodes.probe_all().await {
        Ok(n) => (StatusCode::OK, Json(n)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn list_profiles(State(eng): State<CageEngine>) -> Response {
    match eng.profiles.list_profiles() {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn create_profile(
    State(eng): State<CageEngine>,
    Json(req): Json<CreateProfileRequest>,
) -> Response {
    match eng.profiles.create_profile(req) {
        Ok(p) => (StatusCode::CREATED, Json(p)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn get_profile(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.profiles.get_profile(&id) {
        Ok(Some(p)) => (StatusCode::OK, Json(p)).into_response(),
        Ok(None) => err_resp(StatusCode::NOT_FOUND, "profile not found"),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn update_profile(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    Json(req): Json<UpdateProfileRequest>,
) -> Response {
    match eng.profiles.update_profile(&id, req) {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn delete_profile(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    Query(q): Query<DeleteProfileQuery>,
) -> Response {
    match eng.profiles.delete_profile(&id, q.purge_disk.unwrap_or(false)).await {
        Ok(true) => (StatusCode::OK, Json(json!({ "deleted": true }))).into_response(),
        Ok(false) => err_resp(StatusCode::NOT_FOUND, "profile not found"),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn launch_profile(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.profiles.launch_profile(&id).await {
        Ok(p) => {
            if p.env_config.open_diagnostics_on_launch {
                let diag_res = eng.diagnostics.run_for_cage(&p.id).await.ok();
                let fresh = eng.profiles.get_profile(&p.id).ok().flatten().unwrap_or(p);
                return (
                    StatusCode::OK,
                    Json(json!({ "profile": fresh, "diagnostic": diag_res })),
                )
                    .into_response();
            }
            (StatusCode::OK, Json(json!({ "profile": p }))).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn stop_profile(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.profiles.stop_profile(&id).await {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn open_url_profile(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    Json(body): Json<OpenUrlBody>,
) -> Response {
    match eng.profiles.launch_profile(&id).await {
        Ok(p) => match crate::cdp::open_url_in_browser(p.cdp_port, &body.url).await {
            Ok(tid) => (StatusCode::OK, Json(json!({ "target_id": tid }))).into_response(),
            Err(e) => err_resp(StatusCode::BAD_GATEWAY, &e.to_string()),
        },
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn cleanup_profile_cache(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.profiles.cleanup_profile_cache(&id) {
        Ok(freed) => (StatusCode::OK, Json(json!({ "freed_bytes": freed }))).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn run_profile_diagnostics(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
) -> Response {
    match eng.diagnostics.run_for_cage(&id).await {
        Ok(d) => (StatusCode::OK, Json(d)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_GATEWAY, &e.to_string()),
    }
}

async fn list_diagnostics(
    State(eng): State<CageEngine>,
    Query(q): Query<DiagQuery>,
) -> Response {
    match eng
        .db
        .list_diagnostics(q.cage_id.as_deref(), q.limit.unwrap_or(50).min(200))
    {
        Ok(d) => (StatusCode::OK, Json(d)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn open_session_login(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    body: Option<Json<LoginUrlBody>>,
) -> Response {
    let url = body.and_then(|b| b.0.url);
    match eng.sessions.open_login_page(&id, url.as_deref()).await {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn update_session(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    Json(req): Json<UpdateSessionRequest>,
) -> Response {
    match eng.sessions.update_session(&id, req) {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn start_codex_oauth(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    body: Option<Json<StartOAuthBody>>,
) -> Response {
    let (label, pool) = match body {
        Some(Json(b)) => (b.account_label, b.pool_eligible),
        None => (None, None),
    };
    match eng.auth.start_oauth_flow(&id, label, pool).await {
        Ok(flow) => (StatusCode::ACCEPTED, Json(flow)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn start_direct_codex_oauth(
    State(eng): State<CageEngine>,
    body: Option<Json<crate::models::StartDirectOAuthRequest>>,
) -> Response {
    let req = match body {
        Some(Json(b)) => b,
        None => crate::models::StartDirectOAuthRequest {
            account_label: None,
            node_id: None,
            pool_eligible: None,
            open_system_browser: Some(true),
        },
    };
    match eng.auth.start_direct_oauth_flow(req).await {
        Ok(flow) => (StatusCode::ACCEPTED, Json(flow)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn get_oauth_status(
    State(eng): State<CageEngine>,
    Path(flow_id): Path<String>,
) -> Response {
    match eng.auth.get_oauth_status(&flow_id).await {
        Some(f) => (StatusCode::OK, Json(f)).into_response(),
        None => err_resp(StatusCode::NOT_FOUND, "oauth flow not found"),
    }
}

async fn attach_codex_api_key(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    Json(b): Json<AttachApiKeyBody>,
) -> Response {
    match eng
        .auth
        .attach_api_key(
            &id,
            b.account_label,
            b.api_key,
            b.organization,
            b.concurrency_limit,
            b.pool_eligible,
        )
        .await
    {
        Ok(binding) => (StatusCode::CREATED, Json(binding)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn list_bindings(State(eng): State<CageEngine>) -> Response {
    match eng.db.list_bindings() {
        Ok(list) => (StatusCode::OK, Json(list)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn refresh_binding(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.auth.refresh_oauth_binding(&id).await {
        Ok(_) => match eng.db.get_binding_with_secret_id(&id) {
            Ok(Some((b, _))) => (StatusCode::OK, Json(b)).into_response(),
            _ => err_resp(StatusCode::NOT_FOUND, "binding not found"),
        },
        Err(e) => err_resp(StatusCode::BAD_GATEWAY, &e.to_string()),
    }
}

async fn update_binding_state(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    Json(b): Json<UpdateBindingStateBody>,
) -> Response {
    match eng.db.update_binding_state(
        &id,
        b.scheduler_state,
        b.cooldown_until.as_deref(),
        0,
        b.reason.as_deref(),
    ) {
        Ok(_) => match eng.db.get_binding_with_secret_id(&id) {
            Ok(Some((binding, _))) => (StatusCode::OK, Json(binding)).into_response(),
            _ => err_resp(StatusCode::NOT_FOUND, "binding not found"),
        },
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn delete_binding(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.db.delete_binding(&id) {
        Ok(true) => (StatusCode::OK, Json(json!({ "deleted": true }))).into_response(),
        Ok(false) => err_resp(StatusCode::NOT_FOUND, "binding not found"),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn list_gateway_clients(State(eng): State<CageEngine>) -> Response {
    match eng.db.list_gateway_clients() {
        Ok(list) => (StatusCode::OK, Json(list)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn create_gateway_client(
    State(eng): State<CageEngine>,
    Json(b): Json<CreateGatewayClientBody>,
) -> Response {
    let raw_key = format!("sk-cage-{}", Uuid::new_v4().simple());
    match eng
        .gateway
        .register_client(&b.name, &raw_key, b.allowed_binding_ids)
    {
        Ok(client) => (
            StatusCode::CREATED,
            Json(json!({ "client": client, "api_key": raw_key })),
        )
            .into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn get_gateway_master_key(State(eng): State<CageEngine>) -> Response {
    match eng.gateway.ensure_default_client_key() {
        Ok(k) => (StatusCode::OK, Json(json!({ "api_key": k }))).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn get_analytics(
    State(eng): State<CageEngine>,
    Query(q): Query<AnalyticsQuery>,
) -> Response {
    let range = q.range.as_deref().unwrap_or("24h");
    match eng
        .db
        .query_analytics(range, q.from.as_deref(), q.to.as_deref())
    {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn get_live_telemetry(
    State(eng): State<CageEngine>,
    Query(q): Query<TelemetryQuery>,
) -> Response {
    let w = q.window_secs.unwrap_or(10).clamp(1, 300);
    match eng.db.live_telemetry(w) {
        Ok(snap) => (StatusCode::OK, Json(snap)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn list_themes(State(eng): State<CageEngine>) -> Response {
    match eng.db.list_themes() {
        Ok(list) => (StatusCode::OK, Json(list)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn save_theme(
    State(eng): State<CageEngine>,
    Json(body): Json<UpsertThemeBody>,
) -> Response {
    let bundle = json!({
        "format": "cage-theme-v1",
        "id": body.id,
        "name": body.name,
        "config": body.config
    });
    match validate_cagetheme_bundle(&bundle) {
        Ok((id, name, config)) => {
            let builtin = eng
                .db
                .get_theme(&id)
                .ok()
                .flatten()
                .map(|t| t.builtin)
                .unwrap_or(false);
            let stored = StoredTheme {
                id,
                name,
                builtin,
                config,
                updated_at: crate::db::Database::now_iso(),
            };
            match eng.db.upsert_theme(&stored) {
                Ok(_) => (StatusCode::OK, Json(stored)).into_response(),
                Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
            }
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn import_theme(State(eng): State<CageEngine>, Json(raw): Json<Value>) -> Response {
    match validate_cagetheme_bundle(&raw) {
        Ok((id, name, config)) => {
            let safe_id = if matches!(id.as_str(), "neon" | "pure" | "xp" | "blacksite") {
                format!("{id}-custom-{}", &Uuid::new_v4().simple().to_string()[..6])
            } else {
                id
            };
            let stored = StoredTheme {
                id: safe_id,
                name,
                builtin: false,
                config,
                updated_at: crate::db::Database::now_iso(),
            };
            match eng.db.upsert_theme(&stored) {
                Ok(_) => (StatusCode::CREATED, Json(stored)).into_response(),
                Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
            }
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn export_theme(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.db.get_theme(&id) {
        Ok(Some(t)) => {
            let bundle = json!({
                "format": "cage-theme-v1",
                "id": t.id,
                "name": t.name,
                "config": t.config
            });
            let disp = format!("attachment; filename=\"{}.cagetheme\"", t.id);
            (
                StatusCode::OK,
                [
                    (axum::http::header::CONTENT_TYPE, "application/json; charset=utf-8".to_string()),
                    (axum::http::header::CONTENT_DISPOSITION, disp),
                ],
                serde_json::to_string_pretty(&bundle).unwrap_or_default(),
            )
                .into_response()
        }
        Ok(None) => err_resp(StatusCode::NOT_FOUND, "theme not found"),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn delete_theme(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.db.delete_custom_theme(&id) {
        Ok(true) => (StatusCode::OK, Json(json!({ "deleted": true }))).into_response(),
        Ok(false) => err_resp(StatusCode::BAD_REQUEST, "theme not found or is built-in"),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn get_ui_settings(State(eng): State<CageEngine>) -> Response {
    match eng.db.get_ui_settings() {
        Ok(s) => (StatusCode::OK, Json(s)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn save_ui_settings(
    State(eng): State<CageEngine>,
    Json(body): Json<UiSettings>,
) -> Response {
    match eng.db.save_ui_settings(body) {
        Ok(s) => (StatusCode::OK, Json(s)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn get_connection_settings(State(eng): State<CageEngine>) -> Response {
    match eng.db.get_connection_settings(&eng.cfg) {
        Ok(s) => (StatusCode::OK, Json(s)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn save_connection_settings(
    State(eng): State<CageEngine>,
    Json(body): Json<ConnectionSettings>,
) -> Response {
    match eng.db.save_connection_settings(body) {
        Ok(s) => (StatusCode::OK, Json(s)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn import_nodes_text(
    State(eng): State<CageEngine>,
    Json(body): Json<ImportNodesTextBody>,
) -> Response {
    let default_cc = body
        .default_country
        .unwrap_or_else(|| "US".to_string())
        .to_ascii_uppercase();
    let (tz, lang) = region_defaults(&default_cc);
    let mut imported = 0usize;
    let mut skipped = 0usize;
    for (idx, raw) in body.text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parsed = parse_proxy_line(line, idx + 1, &default_cc, tz, lang);
        match parsed {
            Some(req) => {
                if eng.nodes.create_node(req).is_ok() {
                    imported += 1;
                } else {
                    skipped += 1;
                }
            }
            None => skipped += 1,
        }
    }
    (
        StatusCode::OK,
        Json(json!({ "imported": imported, "skipped": skipped })),
    )
        .into_response()
}

fn parse_proxy_line(
    line: &str,
    idx: usize,
    country: &str,
    tz: &str,
    lang: &str,
) -> Option<CreateNodeRequest> {
    if line.contains("://") {
        let u = url::Url::parse(line).ok()?;
        let scheme = ProxyScheme::parse(u.scheme())?;
        let host = u.host_str()?.to_string();
        let port = u.port_or_known_default()?;
        let username = if u.username().is_empty() {
            None
        } else {
            Some(u.username().to_string())
        };
        let password = u.password().map(|s| s.to_string());
        return Some(CreateNodeRequest {
            label: format!("{}-{}-{idx}", country.to_ascii_lowercase(), host.replace('.', "-")),
            scheme,
            host,
            port,
            username,
            password,
            country: country.to_string(),
            city: String::new(),
            timezone_expected: tz.to_string(),
            lang_expected: lang.to_string(),
            tier: "A".to_string(),
            is_dedicated: true,
        });
    }
    let parts: Vec<&str> = line.split(':').collect();
    if parts.len() >= 2 {
        let host = parts[0].trim().to_string();
        let port: u16 = parts[1].trim().parse().ok()?;
        let username = parts.get(2).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let password = parts.get(3).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        return Some(CreateNodeRequest {
            label: format!("{}-{}-{idx}", country.to_ascii_lowercase(), host.replace('.', "-")),
            scheme: ProxyScheme::Http,
            host,
            port,
            username,
            password,
            country: country.to_string(),
            city: String::new(),
            timezone_expected: tz.to_string(),
            lang_expected: lang.to_string(),
            tier: "A".to_string(),
            is_dedicated: true,
        });
    }
    None
}

async fn get_local_cli_status(State(eng): State<CageEngine>) -> Response {
    match eng.auth.inspect_local_cli_auth() {
        Ok(st) => (StatusCode::OK, Json(st)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn import_local_cli_auth(
    State(eng): State<CageEngine>,
    body: Option<Json<ImportLocalCliBody>>,
) -> Response {
    let (cid, nid) = match body {
        Some(Json(b)) => (b.cage_id, b.node_id),
        None => (None, None),
    };
    match eng.auth.import_local_cli_auth(&eng.profiles, cid, nid) {
        Ok(b) => (StatusCode::CREATED, Json(b)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn import_auth_json(
    State(eng): State<CageEngine>,
    Json(req): Json<ImportAuthJsonRequest>,
) -> Response {
    match eng.auth.import_auth_json(req, &eng.profiles) {
        Ok(b) => (StatusCode::CREATED, Json(b)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn batch_import_accounts(
    State(eng): State<CageEngine>,
    Json(req): Json<BatchImportAccountsRequest>,
) -> Response {
    let mut imported = Vec::new();
    let mut errors = Vec::new();
    for (idx, item) in req.accounts.into_iter().enumerate() {
        let auth_json = if let Some(toks) = item.tokens {
            json!({
                "email": item.email,
                "plan_type": item.plan.clone(),
                "auth_mode": item.auth_mode.unwrap_or_else(|| "chatgpt".to_string()),
                "tokens": toks,
                "OPENAI_API_KEY": item.api_key
            })
        } else {
            json!({
                "email": item.email,
                "plan_type": item.plan.clone(),
                "auth_mode": item.auth_mode.unwrap_or_else(|| "chatgpt".to_string()),
                "OPENAI_API_KEY": item.api_key,
                "tokens": {
                    "access_token": item.access_token.unwrap_or_default(),
                    "refresh_token": item.refresh_token.unwrap_or_default(),
                    "id_token": item.id_token,
                    "account_id": item.chatgpt_account_id
                }
            })
        };
        let single = ImportAuthJsonRequest {
            cage_id: item.cage_id,
            account_label: item.account_label,
            plan: item.plan,
            auth_json,
            pool_eligible: item.pool_eligible.or(req.pool_eligible),
            create_profile_if_missing: Some(true),
            country: item.country.or_else(|| req.default_country.clone()),
            node_id: item.node_id.or_else(|| req.default_node_id.clone()),
            is_caged: item.is_caged,
        };
        match eng.auth.import_auth_json(single, &eng.profiles) {
            Ok(b) => imported.push(b),
            Err(e) => errors.push(format!("#{} {}", idx + 1, e)),
        }
    }
    (
        StatusCode::OK,
        Json(json!({
            "imported_count": imported.len(),
            "imported": imported,
            "errors": errors
        })),
    )
        .into_response()
}

async fn export_accounts_summary(State(eng): State<CageEngine>) -> Response {
    let bindings = eng.db.list_bindings().unwrap_or_default();
    let profiles = eng.db.list_profiles().unwrap_or_default();
    let nodes = eng.db.list_nodes().unwrap_or_default();
    let quotas = eng.db.list_quotas().unwrap_or_default();

    let rows: Vec<Value> = bindings
        .into_iter()
        .map(|b| {
            let prof = profiles.iter().find(|p| p.id == b.cage_id);
            let node = prof
                .and_then(|p| p.active_node_id.as_ref().or(p.primary_node_id.as_ref()))
                .and_then(|nid| nodes.iter().find(|n| &n.id == nid));
            let quota = quotas.iter().find(|q| q.binding_id == b.id);
            json!({
                "id": b.id,
                "account_label": b.account_label,
                "email": b.email,
                "plan": b.plan,
                "auth_type": b.auth_type,
                "chatgpt_account_id": b.chatgpt_account_id,
                "scheduler_state": b.scheduler_state,
                "pool_eligible": b.pool_eligible,
                "concurrency_limit": b.concurrency_limit,
                "cage": prof.map(|p| json!({
                    "id": p.id,
                    "slug": p.slug,
                    "display_name": p.display_name,
                    "is_caged": p.is_caged,
                    "country": p.env_config.country,
                    "timezone": p.env_config.timezone,
                    "lang": p.env_config.lang,
                    "strict_fail_closed": p.env_config.strict_fail_closed
                })),
                "node": node.map(|n| json!({
                    "id": n.id,
                    "label": n.label,
                    "country": n.country,
                    "status": n.status
                })),
                "quota": quota
            })
        })
        .collect();

    let payload = json!({
        "format": "cage-codex-accounts-v1",
        "exported_at": crate::db::Database::now_iso(),
        "secrets_included": false,
        "accounts": rows
    });
    (
        StatusCode::OK,
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/json; charset=utf-8".to_string(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"cage-codex-accounts.json\"".to_string(),
            ),
        ],
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    )
        .into_response()
}

async fn update_binding_config(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    Json(req): Json<UpdateBindingConfigRequest>,
) -> Response {
    match eng.db.update_binding_config(
        &id,
        req.account_label.as_deref(),
        req.plan.as_deref(),
        req.concurrency_limit,
        req.pool_eligible,
        req.scheduler_state,
        req.reset_cooldown.unwrap_or(false),
    ) {
        Ok(_) => match eng.db.get_binding_with_secret_id(&id) {
            Ok(Some((b, _))) => (StatusCode::OK, Json(b)).into_response(),
            _ => err_resp(StatusCode::NOT_FOUND, "binding not found"),
        },
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn activate_binding_cli(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
) -> Response {
    match eng.auth.activate_binding_for_cli(&id).await {
        Ok(st) => (StatusCode::OK, Json(st)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn check_binding_quota(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
    body: Option<Json<CheckQuotaBody>>,
) -> Response {
    let refresh = body.and_then(|b| b.0.refresh).unwrap_or(false);
    match eng.auth.check_binding_quota_and_warmup(&id, refresh, false).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_GATEWAY, &e.to_string()),
    }
}

async fn wakeup_binding(State(eng): State<CageEngine>, Path(id): Path<String>) -> Response {
    match eng.auth.check_binding_quota_and_warmup(&id, true, true).await {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_GATEWAY, &e.to_string()),
    }
}

async fn check_all_quotas(State(eng): State<CageEngine>) -> Response {
    let bindings = eng.db.list_bindings().unwrap_or_default();
    let mut ok_count = 0usize;
    let mut err_count = 0usize;
    let mut results = Vec::new();
    for b in bindings {
        match eng.auth.check_binding_quota_and_warmup(&b.id, false, false).await {
            Ok(v) => {
                ok_count += 1;
                results.push(v);
            }
            Err(e) => {
                err_count += 1;
                results.push(json!({ "binding_id": b.id, "error": e.to_string() }));
            }
        }
    }
    (
        StatusCode::OK,
        Json(json!({ "checked": ok_count, "failed": err_count, "results": results })),
    )
        .into_response()
}

async fn get_profile_codex_env(
    State(eng): State<CageEngine>,
    Path(id): Path<String>,
) -> Response {
    match eng.profiles.get_profile(&id) {
        Ok(Some(p)) => {
            let base_url = format!("http://{}:{}/v1", eng.cfg.bind_host, eng.cfg.listen_port);
            let has_node = p.primary_node_id.is_some() || p.active_node_id.is_some();
            let proxy = if has_node {
                Some(format!("http://127.0.0.1:{}", p.local_fwd_port))
            } else {
                None
            };
            (
                StatusCode::OK,
                Json(json!({
                    "cage_id": p.id,
                    "slug": p.slug,
                    "device_id": p.device_id,
                    "codex_home": p.codex_home_dir,
                    "openai_base_url": base_url,
                    "proxy_url": proxy,
                    "headers": { "X-Cage-Id": p.id },
                    "strict_fail_closed": p.env_config.strict_fail_closed
                })),
            )
                .into_response()
        }
        Ok(None) => err_resp(StatusCode::NOT_FOUND, "profile not found"),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

fn load_frontend_file(rel: &str) -> Option<Vec<u8>> {
    let rel_norm = rel.trim_start_matches('/').replace('\\', "/");
    if rel_norm.is_empty() || rel_norm.contains("..") {
        return None;
    }
    if let Ok(env_dir) = std::env::var("CAGE_FRONTEND_DIR") {
        let p = PathBuf::from(env_dir.trim()).join(&rel_norm);
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(p) {
                return Some(bytes);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p1 = dir.join("frontend").join("dist").join(&rel_norm);
            if p1.is_file() {
                if let Ok(bytes) = std::fs::read(p1) {
                    return Some(bytes);
                }
            }
        }
    }
    if let Some(bytes) = embedded_frontend::get(&rel_norm) {
        return Some(bytes.to_vec());
    }
    let manifest_p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("frontend")
        .join("dist")
        .join(&rel_norm);
    std::fs::read(manifest_p).ok()
}

async fn serve_dashboard_html() -> Response {
    let body = load_frontend_file("index.html")
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_else(|| DASHBOARD_HTML.to_string());
    (
        StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "no-store, no-cache, must-revalidate",
        )],
        Html(body),
    )
        .into_response()
}

async fn serve_frontend_asset(Path(rel): Path<String>) -> Response {
    let clean = rel.trim_start_matches('/');
    if clean.contains("..") {
        return err_resp(StatusCode::BAD_REQUEST, "invalid asset path");
    }
    let rel_path = format!("assets/{clean}");
    match load_frontend_file(&rel_path) {
        Some(bytes) => {
            let ct = if clean.ends_with(".js") {
                "application/javascript; charset=utf-8"
            } else if clean.ends_with(".css") {
                "text/css; charset=utf-8"
            } else if clean.ends_with(".svg") {
                "image/svg+xml"
            } else if clean.ends_with(".png") {
                "image/png"
            } else if clean.ends_with(".ico") {
                "image/x-icon"
            } else if clean.ends_with(".woff2") {
                "font/woff2"
            } else {
                "application/octet-stream"
            };
            (
                StatusCode::OK,
                [(axum::http::header::CONTENT_TYPE, ct)],
                bytes,
            )
                .into_response()
        }
        None => err_resp(StatusCode::NOT_FOUND, "asset not found"),
    }
}

fn err_resp(code: StatusCode, msg: &str) -> Response {
    (
        code,
        Json(ApiError {
            error: msg.to_string(),
        }),
    )
        .into_response()
}

pub fn region_defaults(cc: &str) -> (&'static str, &'static str) {
    match cc.trim().to_ascii_uppercase().as_str() {
        "DE" => ("Europe/Berlin", "de-DE"),
        "NL" => ("Europe/Amsterdam", "nl-NL"),
        "GB" | "UK" => ("Europe/London", "en-GB"),
        "FR" => ("Europe/Paris", "fr-FR"),
        "SE" => ("Europe/Stockholm", "sv-SE"),
        "CH" => ("Europe/Zurich", "de-CH"),
        "CA" => ("America/Toronto", "en-CA"),
        "JP" => ("Asia/Tokyo", "ja-JP"),
        "SG" => ("Asia/Singapore", "en-SG"),
        "AU" => ("Australia/Sydney", "en-AU"),
        "PL" => ("Europe/Warsaw", "pl-PL"),
        "FI" => ("Europe/Helsinki", "fi-FI"),
        "NO" => ("Europe/Oslo", "nb-NO"),
        "DK" => ("Europe/Copenhagen", "da-DK"),
        "IT" => ("Europe/Rome", "it-IT"),
        "ES" => ("Europe/Madrid", "es-ES"),
        "PT" => ("Europe/Lisbon", "pt-PT"),
        "AT" => ("Europe/Vienna", "de-AT"),
        "BE" => ("Europe/Brussels", "nl-BE"),
        "CZ" => ("Europe/Prague", "cs-CZ"),
        "IE" => ("Europe/Dublin", "en-IE"),
        "KR" => ("Asia/Seoul", "ko-KR"),
        "HK" => ("Asia/Hong_Kong", "en-HK"),
        "TW" => ("Asia/Taipei", "zh-TW"),
        "CN" => ("Asia/Shanghai", "zh-CN"),
        "TR" => ("Europe/Istanbul", "tr-TR"),
        "AE" => ("Asia/Dubai", "en-AE"),
        "BR" => ("America/Sao_Paulo", "pt-BR"),
        "IN" => ("Asia/Kolkata", "en-IN"),
        "UA" => ("Europe/Kyiv", "uk-UA"),
        "KZ" => ("Asia/Almaty", "ru-KZ"),
        "RU" => ("Europe/Moscow", "ru-RU"),
        _ => ("America/New_York", "en-US"),
    }
}

pub fn languages_for_locale(lang: &str) -> Vec<String> {
    let clean = lang.trim();
    if clean.is_empty() {
        return vec!["en-US".to_string(), "en".to_string()];
    }
    let short = clean.split(['-', '_']).next().unwrap_or(clean);
    let mut out = vec![clean.to_string()];
    if !short.eq_ignore_ascii_case(clean) {
        out.push(short.to_string());
    }
    if !short.eq_ignore_ascii_case("en") {
        out.push("en-US".to_string());
        out.push("en".to_string());
    }
    out
}

fn default_http_scheme() -> String {
    "http".to_string()
}
fn default_us() -> String {
    "US".to_string()
}
fn default_tier() -> String {
    "A".to_string()
}

const DASHBOARD_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>CAGE CODEX — Control Plane</title>
  <style>
    body { font-family: system-ui, -apple-system, sans-serif; background: #0b0f14; color: #e6edf3; margin: 0; padding: 24px; }
    .wrap { max-width: 1220px; margin: 0 auto; }
    h1 { margin: 0 0 4px; font-size: 22px; }
    .sub { color: #8b949e; font-size: 13px; margin-bottom: 18px; }
    .cards { display: grid; grid-template-columns: repeat(4, 1fr); gap: 12px; margin-bottom: 20px; }
    .card { background: #151b23; border: 1px solid #2b333d; border-radius: 10px; padding: 14px; }
    .k { font-size: 11px; color: #8b949e; text-transform: uppercase; }
    .v { font-size: 20px; font-weight: 700; margin-top: 6px; }
    table { width: 100%; border-collapse: collapse; margin-bottom: 18px; background: #151b23; border-radius: 10px; overflow: hidden; }
    th, td { text-align: left; padding: 10px 12px; border-bottom: 1px solid #232a33; font-size: 13px; }
    th { color: #8b949e; font-weight: 600; background: #10151c; }
    .pill { padding: 2px 8px; border-radius: 999px; font-size: 11px; font-weight: 700; background: #1f2937; }
    .READY,.ONLINE,.PASS,.RUNNING,.ACTIVE { background: #132a1d; color: #3fb950; }
    .RATE_LIMITED,.COOLDOWN,.WARN,.DEGRADED { background: #2b2111; color: #d29922; }
    .AUTH_REQUIRED,.OFFLINE,.ERROR,.DEAD,.FAIL { background: #311618; color: #f85149; }
    h2 { font-size: 15px; margin: 18px 0 8px; }
    button { background: #238636; color: #fff; border: 0; border-radius: 6px; padding: 6px 10px; cursor: pointer; font-size: 12px; }
    button.sec { background: #30363d; }
  </style>
</head>
<body>
<div class="wrap">
  <h1>CAGE CODEX — Standalone Orchestrator</h1>
  <div class="sub">Local API Gateway: <code>/v1/responses</code> · <code>/v1/chat/completions</code> · <button onclick="refresh()">Refresh</button> <button class="sec" onclick="probeAll()">Probe All Nodes</button></div>
  <div class="cards" id="stats"></div>
  <h2>Browser Cages (Profiles)</h2>
  <table><thead><tr><th>Name</th><th>Status</th><th>Session</th><th>Node</th><th>CDP / Fwd</th><th>Disk</th><th>Actions</th></tr></thead><tbody id="profiles"></tbody></table>
  <h2>Codex Bindings & Scheduler</h2>
  <table><thead><tr><th>Label</th><th>Auth</th><th>State</th><th>Active / Max</th><th>Fails</th><th>Actions</th></tr></thead><tbody id="bindings"></tbody></table>
  <h2>Network Nodes</h2>
  <table><thead><tr><th>Label</th><th>Endpoint</th><th>Country</th><th>Status</th><th>Latency</th><th>Observed IP</th></tr></thead><tbody id="nodes"></tbody></table>
  <h2>Recent Requests & Events</h2>
  <table><thead><tr><th>Time</th><th>Module / Endpoint</th><th>Model / Status</th><th>Details</th></tr></thead><tbody id="feed"></tbody></table>
</div>
<script>
const fmtMB = b => (b / (1024*1024)).toFixed(1) + ' MB';
async function refresh() {
  const d = await (await fetch('/api/dashboard/overview')).json();
  const st = d.storage || {};
  const sc = d.scheduler || {};
  document.getElementById('stats').innerHTML = [
    ['Profiles', (d.profiles||[]).length],
    ['Bindings Ready', (sc.ready_count||0) + ' / ' + (sc.total_bindings||0) + ' (Q:' + (sc.queued_requests||0) + ')'],
    ['Nodes Online', (d.nodes||[]).filter(n=>n.status==='ONLINE').length + ' / ' + (d.nodes||[]).length],
    ['Total Footprint', fmtMB(st.total_footprint_bytes||0) + ' / ' + fmtMB(st.budget_bytes||0)]
  ].map(([k,v])=>`<div class="card"><div class="k">${k}</div><div class="v">${v}</div></div>`).join('');

  document.getElementById('profiles').innerHTML = (d.profiles||[]).map(p=>`
    <tr>
      <td><b>${p.display_name}</b><br><code>${p.slug}</code></td>
      <td><span class="pill ${p.runtime_status}">${p.runtime_status}</span></td>
      <td><span class="pill">${p.session_status}</span></td>
      <td><code>${p.active_node_id || 'direct'}</code></td>
      <td>${p.cdp_port} / ${p.local_fwd_port}</td>
      <td>${fmtMB(p.disk_bytes||0)}</td>
      <td>
        <button onclick="act('/api/profiles/${p.id}/launch')">Launch</button>
        <button class="sec" onclick="act('/api/profiles/${p.id}/stop')">Stop</button>
        <button class="sec" onclick="act('/api/profiles/${p.id}/diagnostics')">Diag</button>
      </td>
    </tr>`).join('');

  document.getElementById('bindings').innerHTML = (d.bindings||[]).map(b=>`
    <tr>
      <td><b>${b.account_label}</b></td>
      <td><code>${b.auth_type}</code></td>
      <td><span class="pill ${b.scheduler_state}">${b.scheduler_state}</span></td>
      <td>${b.active_requests} / ${b.concurrency_limit}</td>
      <td>${b.fail_streak}</td>
      <td><button class="sec" onclick="act('/api/bindings/${b.id}/refresh')">Refresh</button></td>
    </tr>`).join('');

  document.getElementById('nodes').innerHTML = (d.nodes||[]).map(n=>`
    <tr>
      <td><b>${n.label}</b></td>
      <td><code>${n.scheme}://${n.host}:${n.port}</code></td>
      <td>${n.country} ${n.city}</td>
      <td><span class="pill ${n.status}">${n.status}</span></td>
      <td>${n.latency_ms != null ? n.latency_ms + ' ms' : '—'}</td>
      <td><code>${n.exit_ip_observed || '—'}</code></td>
    </tr>`).join('');

  const feedRows = [
    ...(d.requests||[]).slice(0,10).map(r=>[r.created_at, r.endpoint, `${r.model} (${r.status_code})`, `${r.duration_ms}ms`]),
    ...(d.events||[]).slice(0,10).map(e=>[e.created_at, e.module, e.level, e.message])
  ].sort((a,b)=>b[0].localeCompare(a[0])).slice(0,15);
  document.getElementById('feed').innerHTML = feedRows.map(r=>`<tr><td>${r[0]}</td><td><code>${r[1]}</code></td><td>${r[2]}</td><td>${r[3]}</td></tr>`).join('');
}
async function act(url) { await fetch(url, { method: 'POST' }); await refresh(); }
async function probeAll() { await act('/api/nodes/probe-all'); }
refresh();
const ws = new WebSocket((location.protocol==='https:'?'wss://':'ws://') + location.host + '/ws/events');
ws.onmessage = () => refresh();
</script>
</body>
</html>"#;
