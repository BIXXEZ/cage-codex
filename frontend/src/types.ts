export type NavTab =
  | 'dashboard'
  | 'accounts'
  | 'nodes'
  | 'gateway'
  | 'logs'
  | 'appearance'
  | 'settings';

export type UiLanguage = 'ru' | 'en';
export type AnalyticsMode = 'spend' | 'requests' | 'tokens';
export type AnalyticsRange = '1h' | '24h' | '7d' | '30d' | 'all' | 'custom';

export type MascotMode =
  | 'idle'
  | 'working'
  | 'busy'
  | 'escape'
  | 'sleep'
  | 'error'
  | 'happy'
  | 'jump'
  | 'offline'
  | 'dance'
  | 'pet';

export interface NetworkNode {
  id: string;
  label: string;
  scheme: 'http' | 'socks5h';
  host: string;
  port: number;
  has_auth: boolean;
  country: string;
  city: string;
  timezone_expected: string;
  lang_expected: string;
  tier: string;
  is_dedicated: boolean;
  status: 'UNKNOWN' | 'ONLINE' | 'DEGRADED' | 'DEAD';
  latency_ms: number | null;
  exit_ip_observed: string | null;
  last_checked_at: string | null;
  last_error: string | null;
  created_at: string;
  updated_at: string;
}

export interface ProfileEnvConfig {
  country: string;
  lang: string;
  languages: string[];
  timezone: string;
  window_width: number;
  window_height: number;
  device_scale_factor: number;
  user_agent_override: string | null;
  platform_override: string | null;
  auto_failover_same_region: boolean;
  open_diagnostics_on_launch: boolean;
  strict_fail_closed: boolean;
  custom_browser_bin: string | null;
}

export interface CageProfile {
  id: string;
  slug: string;
  display_name: string;
  data_dir: string;
  codex_home_dir: string;
  device_id: string;
  cdp_port: number;
  local_fwd_port: number;
  primary_node_id: string | null;
  active_node_id: string | null;
  backup_node_ids: string[];
  env_config: ProfileEnvConfig;
  is_caged?: boolean;
  runtime_status: 'STOPPED' | 'STARTING' | 'RUNNING' | 'STOPPING' | 'ERROR';
  browser_pid: number | null;
  session_status: 'UNKNOWN' | 'LOGIN_REQUIRED' | 'ACTIVE' | 'ACTION_REQUIRED' | 'EXPIRED';
  session_note: string | null;
  session_timer_until: string | null;
  last_diag_id: string | null;
  disk_bytes: number;
  created_at: string;
  updated_at: string;
}

export interface NetworkDiagnostic {
  id: string;
  cage_id: string;
  node_id: string | null;
  exit_ip: string | null;
  expected_ip: string | null;
  ip_match: boolean;
  webrtc_candidates: string[];
  webrtc_leak: boolean;
  dns_leak: boolean;
  tz_actual: string | null;
  lang_actual: string | null;
  tz_match: boolean;
  lang_match: boolean;
  target_reachable: boolean;
  latency_ms: number | null;
  verdict: 'PASS' | 'WARN' | 'FAIL';
  summary: string;
  checked_at: string;
}

export interface CodexBinding {
  id: string;
  cage_id: string;
  auth_type: 'oauth' | 'api_key';
  account_label: string;
  plan: string;
  chatgpt_account_id: string | null;
  email: string | null;
  token_expires_at: string | null;
  last_refresh_at: string | null;
  scheduler_state:
    | 'READY'
    | 'ACTIVE'
    | 'RATE_LIMITED'
    | 'COOLDOWN'
    | 'AUTH_REQUIRED'
    | 'OFFLINE'
    | 'ERROR';
  cooldown_until: string | null;
  concurrency_limit: number;
  active_requests: number;
  fail_streak: number;
  pool_eligible: boolean;
  last_error: string | null;
  created_at: string;
  updated_at: string;
}

export interface QuotaSnapshot {
  binding_id: string;
  window_5h_used_pct: number | null;
  window_5h_reset_at: string | null;
  window_7d_used_pct: number | null;
  window_7d_reset_at: string | null;
  rpm_remaining: number | null;
  tpm_remaining: number | null;
  rpm_limit: number | null;
  tpm_limit: number | null;
  source: string;
  updated_at: string;
}

export interface RequestRecord {
  id: string;
  trace_id: string;
  client_id: string | null;
  binding_id: string | null;
  cage_id: string | null;
  node_id: string | null;
  model: string;
  endpoint: string;
  stream: boolean;
  status_code: number;
  prompt_tokens: number | null;
  completion_tokens: number | null;
  cached_input_tokens: number | null;
  cost_usd_actual: number | null;
  cost_usd_estimated: number | null;
  latency_ttft_ms: number | null;
  duration_ms: number;
  error_category: string | null;
  created_at: string;
}

export interface AppEvent {
  id: string;
  level: string;
  module: string;
  cage_id: string | null;
  binding_id: string | null;
  message: string;
  created_at: string;
}

export interface SchedulerStatus {
  queued_requests: number;
  max_queue_depth: number;
  total_bindings: number;
  ready_count: number;
  active_count: number;
  rate_limited_count: number;
  cooldown_count: number;
  auth_required_count: number;
  offline_count: number;
  error_count: number;
}

export interface StorageSummary {
  data_dir: string;
  browser_bin: string | null;
  browser_engine_bytes: number;
  profiles_total_bytes: number;
  db_bytes: number;
  total_footprint_bytes: number;
  budget_bytes: number;
  within_budget: boolean;
  per_profile_bytes: [string, string, number][];
}

export interface GatewayClient {
  id: string;
  name: string;
  key_prefix: string;
  allowed_binding_ids: string[];
  enabled: boolean;
  created_at: string;
  last_used_at: string | null;
}

export interface DashboardOverview {
  profiles: CageProfile[];
  nodes: NetworkNode[];
  bindings: CodexBinding[];
  quotas: QuotaSnapshot[];
  diagnostics: NetworkDiagnostic[];
  requests: RequestRecord[];
  events: AppEvent[];
  scheduler: SchedulerStatus | null;
  storage: StorageSummary | null;
  forwarders: Record<string, [number, number, number, number, number]>;
}

export interface AnalyticsBucket {
  ts: string;
  label: string;
  spend_actual_usd: number;
  spend_estimated_usd: number;
  requests_total: number;
  requests_success: number;
  requests_failed: number;
  input_tokens: number;
  output_tokens: number;
  cached_input_tokens: number;
}

export interface AnalyticsResponse {
  range: string;
  total_spend_actual_usd: number;
  total_spend_estimated_usd: number;
  spend_delta_pct: number | null;
  total_requests: number;
  success_requests: number;
  failed_requests: number;
  requests_delta_pct: number | null;
  total_input_tokens: number;
  total_output_tokens: number;
  total_cached_input_tokens: number;
  buckets: AnalyticsBucket[];
}

export interface LiveTelemetrySnapshot {
  active_requests: number;
  in_tokens_per_sec: number;
  out_tokens_per_sec: number;
  cached_tokens_per_sec: number;
  window_seconds: number;
  updated_at: string;
}

export interface ThemeConfig {
  id: string;
  family?: string;
  name: string;
  mode: 'dark' | 'light';
  palette: {
    bg: string;
    surface: string;
    surfaceAlt: string;
    text: string;
    muted: string;
    border: string;
    primary: string;
    secondary: string;
    accent: string;
    warning: string;
    danger: string;
  };
  typography: {
    fontFamily: string;
    monoFamily: string;
    baseSizePx: number;
  };
  shape: {
    radiusPx: number;
    borderWidthPx: number;
    buttonShape: 'rounded' | 'pill' | 'sharp' | 'chamfer' | 'bevel';
    windowStyle: 'cyber' | 'macos' | 'xp' | 'brutalist';
    density: 'compact' | 'comfortable' | 'spacious';
  };
  effects: {
    glowIntensity: number;
    panelOpacity: number;
    blurPx: number;
    decorationsEnabled: boolean;
    backgroundEffect: number;
    texture: 'none' | 'grid' | 'halftone' | 'luna';
  };
  bgImage?: string;
  customIconUrl?: string;
  mascotMediaUrl?: string;
  chartStyle: 'neon' | 'minimal' | 'retro' | 'hatched';
  iconPack: 'cyber' | 'minimal' | 'retro' | 'mono';
  mascot: {
    theme: string;
    cage: 'round' | 'hex' | 'square';
    head: 'cloud' | 'round' | 'square';
    faceStyle: 'terminal' | 'eyes' | 'dots';
    barCount: number;
    glow: number;
    texture: boolean;
    bg: string;
    ink: string;
    shell: string;
    shade: string;
    face: string;
    eye: string;
    metal: string;
    accent: string;
  };
}

export interface StoredTheme {
  id: string;
  name: string;
  builtin: boolean;
  config: ThemeConfig;
  updated_at: string;
}

export interface DashboardBlockLayout {
  id: 'analytics' | 'stats' | 'accounts' | 'mascot';
  visible: boolean;
  span: number; // 1..12
  x?: number; // percentage 0..85 in free desktop mode
  y?: number; // px in free desktop mode
  w?: number; // percentage 20..100 in free desktop mode
  z?: number;
}

export interface LayoutPreset {
  density: 'compact' | 'expanded';
  mascotSlot: 'right' | 'left' | 'floating';
  layoutMode?: 'grid' | 'free';
  blocks: DashboardBlockLayout[];
}

export interface UiSettings {
  language: UiLanguage;
  active_theme_id: string;
  privacy_mode: boolean;
  mascot_enabled: boolean;
  mascot_frequency: number;
  low_performance: boolean;
  reduced_motion: boolean;
  ui_sounds: boolean;
  active_layout_preset: string;
  layouts_json: Record<string, LayoutPreset>;
  updated_at: string;
}

export interface ConnectionSettings {
  routing_strategy: 'auto' | 'quota_first' | 'least_loaded' | 'round_robin' | 'sticky_cage';
  gateway_mode: 'native' | 'official_first' | 'pool_only';
  global_proxy_enabled: boolean;
  global_proxy_url: string;
  no_proxy_hosts: string;
  strict_fail_closed_default: boolean;
  auto_failover_same_region: boolean;
  max_queue_depth: number;
  queue_wait_timeout_ms: number;
  connect_timeout_secs: number;
  request_timeout_secs: number;
  retry_credentials_attempts: number;
  session_affinity_enabled: boolean;
  session_affinity_ttl_mins: number;
  auto_switch_enabled: boolean;
  auto_switch_5h_threshold_pct: number;
  auto_switch_weekly_threshold_pct: number;
  restrict_free_accounts: boolean;
  disable_cooling: boolean;
  auto_refresh_minutes: number;
  codex_auto_sync_cli_auth: boolean;
  openai_api_base: string;
  codex_backend_base: string;
  openai_auth_base: string;
  oauth_client_id: string;
  ip_echo_url: string;
  updated_at: string;
}

export interface LocalCliAuthStatus {
  codex_home: string;
  auth_json_path: string;
  exists: boolean;
  auth_mode: string | null;
  valid_auth_mode: boolean;
  email: string | null;
  plan: string | null;
  chatgpt_account_id: string | null;
  matched_binding_id: string | null;
  last_refresh: string | null;
}

export interface BatchImportAccountEntry {
  cage_id?: string;
  account_label?: string;
  email?: string;
  plan?: string;
  auth_mode?: string;
  access_token?: string;
  refresh_token?: string;
  id_token?: string;
  chatgpt_account_id?: string;
  api_key?: string;
  tokens?: Record<string, unknown>;
  pool_eligible?: boolean;
  country?: string;
  node_id?: string;
  is_caged?: boolean;
}

export interface UpdaterConfig {
  github_repo: string;
  auto_check: boolean;
  include_prereleases: boolean;
  last_checked_at: string | null;
  last_known_tag: string | null;
}

export interface ReleaseAssetInfo {
  name: string;
  download_url: string;
  size: number;
  sha256: string | null;
}

export interface UpdateReleaseInfo {
  tag_name: string;
  version: string;
  name: string;
  body: string;
  published_at: string;
  html_url: string;
  prerelease: boolean;
  recommended_asset: ReleaseAssetInfo | null;
  assets: ReleaseAssetInfo[];
}

export interface UpdateStatusSnapshot {
  current_version: string;
  state: 'idle' | 'checking' | 'up_to_date' | 'available' | 'downloading' | 'verifying' | 'installing' | 'error';
  update_available: boolean;
  config: UpdaterConfig;
  latest_release: UpdateReleaseInfo | null;
  downloaded_bytes: number;
  total_bytes: number | null;
  progress_pct: number | null;
  sha256_verified: boolean;
  local_installer_path: string | null;
  message: string | null;
  error: string | null;
}
