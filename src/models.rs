use serde::{Deserialize, Serialize};

/// Upstream proxy protocol supported by the built-in forwarder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyScheme {
    Http,
    Socks5h,
}

impl ProxyScheme {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Socks5h => "socks5h",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "http" | "https" => Some(Self::Http),
            "socks5" | "socks5h" => Some(Self::Socks5h),
            _ => None,
        }
    }
}

/// Health status of a network proxy node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NodeStatus {
    Unknown,
    Online,
    Degraded,
    Dead,
}

impl NodeStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unknown => "UNKNOWN",
            Self::Online => "ONLINE",
            Self::Degraded => "DEGRADED",
            Self::Dead => "DEAD",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "ONLINE" => Self::Online,
            "DEGRADED" => Self::Degraded,
            "DEAD" => Self::Dead,
            _ => Self::Unknown,
        }
    }
}

/// Browser profile runtime state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProfileRuntimeStatus {
    Stopped,
    Starting,
    Running,
    Stopping,
    Error,
}

impl ProfileRuntimeStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Stopped => "STOPPED",
            Self::Starting => "STARTING",
            Self::Running => "RUNNING",
            Self::Stopping => "STOPPING",
            Self::Error => "ERROR",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "STARTING" => Self::Starting,
            "RUNNING" => Self::Running,
            "STOPPING" => Self::Stopping,
            "ERROR" => Self::Error,
            _ => Self::Stopped,
        }
    }
}

/// User web-session status inside the profile browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionStatus {
    Unknown,
    LoginRequired,
    Active,
    ActionRequired,
    Expired,
}

impl SessionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unknown => "UNKNOWN",
            Self::LoginRequired => "LOGIN_REQUIRED",
            Self::Active => "ACTIVE",
            Self::ActionRequired => "ACTION_REQUIRED",
            Self::Expired => "EXPIRED",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "LOGIN_REQUIRED" => Self::LoginRequired,
            "ACTIVE" => Self::Active,
            "ACTION_REQUIRED" => Self::ActionRequired,
            "EXPIRED" => Self::Expired,
            _ => Self::Unknown,
        }
    }
}

/// Diagnostic verdict produced after running browser network checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DiagVerdict {
    Pass,
    Warn,
    Fail,
}

impl DiagVerdict {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "PASS" => Self::Pass,
            "WARN" => Self::Warn,
            _ => Self::Fail,
        }
    }
}

/// Supported Codex authorization tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthType {
    Oauth,
    ApiKey,
}

impl AuthType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Oauth => "oauth",
            Self::ApiKey => "api_key",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "oauth" => Some(Self::Oauth),
            "api_key" | "apikey" => Some(Self::ApiKey),
            _ => None,
        }
    }
}

/// Resource Scheduler finite-state machine states (Section 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SchedulerState {
    Ready,
    Active,
    RateLimited,
    Cooldown,
    AuthRequired,
    Offline,
    Error,
}

impl SchedulerState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ready => "READY",
            Self::Active => "ACTIVE",
            Self::RateLimited => "RATE_LIMITED",
            Self::Cooldown => "COOLDOWN",
            Self::AuthRequired => "AUTH_REQUIRED",
            Self::Offline => "OFFLINE",
            Self::Error => "ERROR",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "READY" => Self::Ready,
            "ACTIVE" => Self::Active,
            "RATE_LIMITED" => Self::RateLimited,
            "COOLDOWN" => Self::Cooldown,
            "AUTH_REQUIRED" => Self::AuthRequired,
            "OFFLINE" => Self::Offline,
            _ => Self::Error,
        }
    }
}

/// Persisted proxy node metadata (credentials live in encrypted Vault).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkNode {
    pub id: String,
    pub label: String,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: u16,
    pub has_auth: bool,
    pub country: String,
    pub city: String,
    pub timezone_expected: String,
    pub lang_expected: String,
    pub tier: String,
    pub is_dedicated: bool,
    pub status: NodeStatus,
    pub latency_ms: Option<i64>,
    pub exit_ip_observed: Option<String>,
    pub last_checked_at: Option<String>,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Request payload for creating or updating a network node.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateNodeRequest {
    pub label: String,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    #[serde(default = "default_country")]
    pub country: String,
    #[serde(default)]
    pub city: String,
    #[serde(default = "default_tz")]
    pub timezone_expected: String,
    #[serde(default = "default_lang")]
    pub lang_expected: String,
    #[serde(default = "default_tier")]
    pub tier: String,
    #[serde(default = "default_true")]
    pub is_dedicated: bool,
}

/// Regional and display environment configuration for a Chromium cage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileEnvConfig {
    pub country: String,
    pub lang: String,
    pub languages: Vec<String>,
    pub timezone: String,
    pub window_width: u32,
    pub window_height: u32,
    pub device_scale_factor: f64,
    pub user_agent_override: Option<String>,
    pub platform_override: Option<String>,
    pub auto_failover_same_region: bool,
    pub open_diagnostics_on_launch: bool,
    #[serde(default = "default_true")]
    pub strict_fail_closed: bool,
    pub custom_browser_bin: Option<String>,
}

impl Default for ProfileEnvConfig {
    fn default() -> Self {
        Self {
            country: "US".to_string(),
            lang: "en-US".to_string(),
            languages: vec!["en-US".to_string(), "en".to_string()],
            timezone: "America/New_York".to_string(),
            window_width: 1280,
            window_height: 900,
            device_scale_factor: 1.0,
            user_agent_override: None,
            platform_override: None,
            auto_failover_same_region: false,
            open_diagnostics_on_launch: true,
            strict_fail_closed: true,
            custom_browser_bin: None,
        }
    }
}

/// Isolated browser cage profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CageProfile {
    pub id: String,
    pub slug: String,
    pub display_name: String,
    pub data_dir: String,
    #[serde(default)]
    pub codex_home_dir: String,
    #[serde(default)]
    pub device_id: String,
    pub cdp_port: u16,
    pub local_fwd_port: u16,
    pub primary_node_id: Option<String>,
    pub active_node_id: Option<String>,
    pub backup_node_ids: Vec<String>,
    pub env_config: ProfileEnvConfig,
    #[serde(default = "default_true")]
    pub is_caged: bool,
    pub runtime_status: ProfileRuntimeStatus,
    pub browser_pid: Option<u32>,
    pub session_status: SessionStatus,
    pub session_note: Option<String>,
    pub session_timer_until: Option<String>,
    pub last_diag_id: Option<String>,
    pub disk_bytes: u64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateProfileRequest {
    pub display_name: String,
    pub slug: Option<String>,
    pub primary_node_id: Option<String>,
    #[serde(default)]
    pub backup_node_ids: Vec<String>,
    #[serde(default)]
    pub env_config: ProfileEnvConfig,
    #[serde(default)]
    pub inherit_node_env: Option<bool>,
    #[serde(default)]
    pub is_caged: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProfileRequest {
    pub display_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub primary_node_id: Option<Option<String>>,
    pub backup_node_ids: Option<Vec<String>>,
    pub env_config: Option<ProfileEnvConfig>,
    #[serde(default)]
    pub inherit_node_env: Option<bool>,
    #[serde(default)]
    pub is_caged: Option<bool>,
}

fn deserialize_optional_nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Some(Option::deserialize(deserializer)?))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSessionRequest {
    pub session_status: SessionStatus,
    pub session_note: Option<String>,
    pub session_timer_until: Option<String>,
}

/// Result of a live browser network diagnostic pass.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkDiagnostic {
    pub id: String,
    pub cage_id: String,
    pub node_id: Option<String>,
    pub exit_ip: Option<String>,
    pub expected_ip: Option<String>,
    pub ip_match: bool,
    pub webrtc_candidates: Vec<String>,
    pub webrtc_leak: bool,
    pub dns_leak: bool,
    pub tz_actual: Option<String>,
    pub lang_actual: Option<String>,
    pub tz_match: bool,
    pub lang_match: bool,
    pub target_reachable: bool,
    pub latency_ms: Option<i64>,
    pub verdict: DiagVerdict,
    pub summary: String,
    pub checked_at: String,
}

/// Authorized Codex binding attached to a cage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodexBinding {
    pub id: String,
    pub cage_id: String,
    pub auth_type: AuthType,
    pub account_label: String,
    #[serde(default = "default_plan")]
    pub plan: String,
    pub chatgpt_account_id: Option<String>,
    pub email: Option<String>,
    pub token_expires_at: Option<String>,
    pub last_refresh_at: Option<String>,
    pub scheduler_state: SchedulerState,
    pub cooldown_until: Option<String>,
    pub concurrency_limit: u32,
    pub active_requests: u32,
    pub fail_streak: u32,
    pub pool_eligible: bool,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Rate limit & usage snapshot for a binding.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaSnapshot {
    pub binding_id: String,
    pub window_5h_used_pct: Option<f64>,
    pub window_5h_reset_at: Option<String>,
    pub window_7d_used_pct: Option<f64>,
    pub window_7d_reset_at: Option<String>,
    pub rpm_remaining: Option<i64>,
    pub tpm_remaining: Option<i64>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
    pub source: String,
    pub updated_at: String,
}

/// Decrypted secret material held strictly in memory during active calls.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VaultSecretPayload {
    NodeAuth {
        username: String,
        password: String,
    },
    ApiKey {
        api_key: String,
        organization: Option<String>,
    },
    OAuthTokens {
        access_token: String,
        refresh_token: String,
        id_token: Option<String>,
        chatgpt_account_id: Option<String>,
        email: Option<String>,
    },
    GatewayMasterKey {
        key: String,
    },
}

/// Gateway client credential metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayClient {
    pub id: String,
    pub name: String,
    pub key_prefix: String,
    pub allowed_binding_ids: Vec<String>,
    pub enabled: bool,
    pub created_at: String,
    pub last_used_at: Option<String>,
}

/// Recorded API request entry for Dashboard history and analytics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestRecord {
    pub id: String,
    pub trace_id: String,
    pub client_id: Option<String>,
    pub binding_id: Option<String>,
    pub cage_id: Option<String>,
    pub node_id: Option<String>,
    pub model: String,
    pub endpoint: String,
    pub stream: bool,
    pub status_code: u16,
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    #[serde(default)]
    pub cached_input_tokens: Option<i64>,
    #[serde(default)]
    pub cost_usd_actual: Option<f64>,
    #[serde(default)]
    pub cost_usd_estimated: Option<f64>,
    pub latency_ttft_ms: Option<i64>,
    pub duration_ms: i64,
    pub error_category: Option<String>,
    pub created_at: String,
}

/// Real-time live telemetry throughput snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveTelemetrySnapshot {
    pub active_requests: u32,
    pub in_tokens_per_sec: f64,
    pub out_tokens_per_sec: f64,
    pub cached_tokens_per_sec: f64,
    pub window_seconds: u64,
    pub updated_at: String,
}

/// Single bucket in the Dashboard analytics time series.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsBucket {
    pub ts: String,
    pub label: String,
    pub spend_actual_usd: f64,
    pub spend_estimated_usd: f64,
    pub requests_total: u64,
    pub requests_success: u64,
    pub requests_failed: u64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cached_input_tokens: i64,
}

/// Aggregated analytics response for Spend | Requests | Tokens modes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsResponse {
    pub range: String,
    pub total_spend_actual_usd: f64,
    pub total_spend_estimated_usd: f64,
    pub spend_delta_pct: Option<f64>,
    pub total_requests: u64,
    pub success_requests: u64,
    pub failed_requests: u64,
    pub requests_delta_pct: Option<f64>,
    pub total_input_tokens: i64,
    pub total_output_tokens: i64,
    pub total_cached_input_tokens: i64,
    pub buckets: Vec<AnalyticsBucket>,
}

/// Declarative persisted UI preferences (language, theme, privacy mode, layout presets, perf toggles).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiSettings {
    #[serde(default = "default_ui_language")]
    pub language: String,
    pub active_theme_id: String,
    pub privacy_mode: bool,
    pub mascot_enabled: bool,
    pub mascot_frequency: u32,
    pub low_performance: bool,
    pub reduced_motion: bool,
    pub ui_sounds: bool,
    pub active_layout_preset: String,
    pub layouts_json: serde_json::Value,
    pub updated_at: String,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            language: "ru".to_string(),
            active_theme_id: "neon".to_string(),
            privacy_mode: false,
            mascot_enabled: true,
            mascot_frequency: 65,
            low_performance: false,
            reduced_motion: false,
            ui_sounds: false,
            active_layout_preset: "default".to_string(),
            layouts_json: serde_json::json!({
                "default": {
                    "density": "compact",
                    "mascotSlot": "right",
                    "blocks": [
                        { "id": "analytics", "visible": true, "span": 8 },
                        { "id": "stats", "visible": true, "span": 4 },
                        { "id": "accounts", "visible": true, "span": 9 },
                        { "id": "mascot", "visible": true, "span": 3 }
                    ]
                }
            }),
            updated_at: String::new(),
        }
    }
}

/// Persisted declarative visual theme stored in SQLite (or imported/exported as `.cagetheme`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredTheme {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    pub config: serde_json::Value,
    pub updated_at: String,
}

/// Real-time event pushed over WebSocket and persisted for Dashboard alerts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEvent {
    pub id: String,
    pub level: String,
    pub module: String,
    pub cage_id: Option<String>,
    pub binding_id: Option<String>,
    pub message: String,
    pub created_at: String,
}

/// Aggregated disk storage telemetry across profiles and engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSummary {
    pub data_dir: String,
    pub browser_bin: Option<String>,
    pub browser_engine_bytes: u64,
    pub profiles_total_bytes: u64,
    pub db_bytes: u64,
    pub total_footprint_bytes: u64,
    pub budget_bytes: u64,
    pub within_budget: bool,
    pub per_profile_bytes: Vec<(String, String, u64)>,
}

fn default_country() -> String {
    "US".to_string()
}
fn default_tz() -> String {
    "America/New_York".to_string()
}
fn default_lang() -> String {
    "en-US".to_string()
}
fn default_tier() -> String {
    "A".to_string()
}
fn default_true() -> bool {
    true
}
fn default_plan() -> String {
    "Plus".to_string()
}
fn default_ui_language() -> String {
    "ru".to_string()
}

/// Persistent network, upstream, proxy, queue, and Cockpit auto-switch policy settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionSettings {
    pub routing_strategy: String, // "auto" | "quota_first" | "least_loaded" | "round_robin" | "sticky_cage"
    pub gateway_mode: String,     // "native" | "official_first" | "pool_only"
    pub global_proxy_enabled: bool,
    pub global_proxy_url: String,
    pub no_proxy_hosts: String,
    pub strict_fail_closed_default: bool,
    pub auto_failover_same_region: bool,
    pub max_queue_depth: usize,
    pub queue_wait_timeout_ms: u64,
    pub connect_timeout_secs: u64,
    pub request_timeout_secs: u64,
    pub retry_credentials_attempts: u32,
    pub session_affinity_enabled: bool,
    pub session_affinity_ttl_mins: u64,
    pub auto_switch_enabled: bool,
    pub auto_switch_5h_threshold_pct: f64,
    pub auto_switch_weekly_threshold_pct: f64,
    pub restrict_free_accounts: bool,
    pub disable_cooling: bool,
    pub auto_refresh_minutes: u32,
    pub codex_auto_sync_cli_auth: bool,
    pub openai_api_base: String,
    pub codex_backend_base: String,
    pub openai_auth_base: String,
    pub oauth_client_id: String,
    pub ip_echo_url: String,
    pub updated_at: String,
}

impl ConnectionSettings {
    pub fn from_app_config(cfg: &crate::config::AppConfig) -> Self {
        Self {
            routing_strategy: "auto".to_string(),
            gateway_mode: "native".to_string(),
            global_proxy_enabled: false,
            global_proxy_url: String::new(),
            no_proxy_hosts: "127.0.0.1,localhost,::1".to_string(),
            strict_fail_closed_default: true,
            auto_failover_same_region: false,
            max_queue_depth: cfg.max_queue_depth,
            queue_wait_timeout_ms: cfg.queue_wait_timeout_ms,
            connect_timeout_secs: 12,
            request_timeout_secs: 120,
            retry_credentials_attempts: 2,
            session_affinity_enabled: true,
            session_affinity_ttl_mins: 60,
            auto_switch_enabled: true,
            auto_switch_5h_threshold_pct: 5.0,
            auto_switch_weekly_threshold_pct: 5.0,
            restrict_free_accounts: false,
            disable_cooling: false,
            auto_refresh_minutes: 10,
            codex_auto_sync_cli_auth: true,
            openai_api_base: cfg.openai_api_base.clone(),
            codex_backend_base: cfg.codex_backend_base.clone(),
            openai_auth_base: cfg.openai_auth_base.clone(),
            oauth_client_id: cfg.oauth_client_id.clone(),
            ip_echo_url: cfg.ip_echo_url.clone(),
            updated_at: String::new(),
        }
    }
}

/// Editable per-binding Cockpit scheduler/account fields.
#[derive(Debug, Clone, Deserialize)]
pub struct UpdateBindingConfigRequest {
    pub account_label: Option<String>,
    pub plan: Option<String>,
    pub concurrency_limit: Option<u32>,
    pub pool_eligible: Option<bool>,
    pub scheduler_state: Option<SchedulerState>,
    pub reset_cooldown: Option<bool>,
}

/// Safe inspection of the host Codex CLI/Desktop `~/.codex/auth.json` file (no secrets exposed).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalCliAuthStatus {
    pub codex_home: String,
    pub auth_json_path: String,
    pub exists: bool,
    pub auth_mode: Option<String>,
    pub valid_auth_mode: bool,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub chatgpt_account_id: Option<String>,
    pub matched_binding_id: Option<String>,
    pub last_refresh: Option<String>,
}

/// Request to import an official Codex `auth.json` payload (or Cockpit token entry) into Vault.
#[derive(Debug, Clone, Deserialize)]
pub struct ImportAuthJsonRequest {
    pub cage_id: Option<String>,
    pub account_label: Option<String>,
    pub plan: Option<String>,
    pub auth_json: serde_json::Value,
    pub pool_eligible: Option<bool>,
    pub create_profile_if_missing: Option<bool>,
    pub country: Option<String>,
    pub node_id: Option<String>,
    #[serde(default)]
    pub is_caged: Option<bool>,
}

/// Request to authorize Codex directly via the user's own default desktop browser (no KC cage).
#[derive(Debug, Clone, Deserialize)]
pub struct StartDirectOAuthRequest {
    pub account_label: Option<String>,
    pub node_id: Option<String>,
    pub pool_eligible: Option<bool>,
    pub open_system_browser: Option<bool>,
}

/// One entry inside a Cockpit-style batch account import payload.
#[derive(Debug, Clone, Deserialize)]
pub struct BatchImportAccountEntry {
    pub cage_id: Option<String>,
    pub account_label: Option<String>,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub auth_mode: Option<String>,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub chatgpt_account_id: Option<String>,
    pub api_key: Option<String>,
    pub tokens: Option<serde_json::Value>,
    pub pool_eligible: Option<bool>,
    pub country: Option<String>,
    pub node_id: Option<String>,
    #[serde(default)]
    pub is_caged: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BatchImportAccountsRequest {
    pub accounts: Vec<BatchImportAccountEntry>,
    pub default_node_id: Option<String>,
    pub default_country: Option<String>,
    pub pool_eligible: Option<bool>,
}
