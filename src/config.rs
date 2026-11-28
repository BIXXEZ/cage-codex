use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Runtime configuration for the standalone CAGE CODEX backend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Root directory for SQLite DB, Vault master key, and browser profiles.
    /// Defaults to `J:\cage-codex` if drive `J:\` exists (keeping system drive `C:\` light),
    /// otherwise `<exe_dir>/cage-codex-data`.
    pub data_dir: PathBuf,
    /// Optional explicit Chromium/Chrome binary path. Auto-discovered if `None`.
    pub browser_bin: Option<PathBuf>,
    /// Bind host (always forced to loopback for safety).
    pub bind_host: String,
    /// Unified port serving Gateway (`/v1/*`), Control API (`/api/*`), WS (`/ws/events`),
    /// Diagnostic runner (`/diag/*`), and built-in status page (`/`).
    pub listen_port: u16,
    /// Dedicated OAuth PKCE localhost callback port (Codex standard is 1455).
    pub oauth_callback_port: u16,
    /// Port range for per-profile built-in proxy forwarders.
    pub fwd_port_start: u16,
    pub fwd_port_end: u16,
    /// Port range for per-profile Chromium CDP debugging ports.
    pub cdp_port_start: u16,
    pub cdp_port_end: u16,
    /// Total disk budget in MB across engine + all profiles (default: 2048 MB = 2 GB).
    pub max_total_disk_mb: u64,
    /// Chromium `--disk-cache-size` cap per profile in bytes (default: 20 MB).
    pub disk_cache_size_bytes: u64,
    /// Chromium `--media-cache-size` cap per profile in bytes (default: 10 MB).
    pub media_cache_size_bytes: u64,
    /// Prune ephemeral Chromium caches (`Cache`, `Code Cache`, `GPUCache`, etc.) on graceful stop.
    pub prune_caches_on_stop: bool,
    /// Default upstream OpenAI Platform API base URL (for `api_key` bindings).
    pub openai_api_base: String,
    /// Default OpenAI OAuth issuer base URL.
    pub openai_auth_base: String,
    /// Default Codex ChatGPT backend base URL (for `oauth` bindings).
    pub codex_backend_base: String,
    /// Official OpenAI OAuth client_id used by Codex CLI.
    pub oauth_client_id: String,
    /// Maximum concurrent requests queued waiting for a scheduler slot.
    pub max_queue_depth: usize,
    /// Maximum milliseconds a request may wait in the scheduler queue before 429/503.
    pub queue_wait_timeout_ms: u64,
    /// Interval in seconds for background node health probes.
    pub node_probe_interval_secs: u64,
    /// Probe URL for live Exit IP inspection.
    pub ip_echo_url: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            data_dir: default_data_dir(),
            browser_bin: discover_browser_binary(),
            bind_host: "127.0.0.1".to_string(),
            listen_port: 17420,
            oauth_callback_port: 1455,
            fwd_port_start: 18500,
            fwd_port_end: 18900,
            cdp_port_start: 9600,
            cdp_port_end: 9900,
            max_total_disk_mb: 2048,
            disk_cache_size_bytes: 20 * 1024 * 1024,
            media_cache_size_bytes: 10 * 1024 * 1024,
            prune_caches_on_stop: true,
            openai_api_base: std::env::var("CAGE_OPENAI_API_BASE")
                .unwrap_or_else(|_| "https://api.openai.com/v1".to_string()),
            openai_auth_base: std::env::var("CAGE_OPENAI_AUTH_BASE")
                .unwrap_or_else(|_| "https://auth.openai.com".to_string()),
            codex_backend_base: std::env::var("CAGE_CODEX_BACKEND_BASE")
                .unwrap_or_else(|_| "https://chatgpt.com/backend-api/codex".to_string()),
            oauth_client_id: std::env::var("CAGE_OAUTH_CLIENT_ID")
                .unwrap_or_else(|_| "app_EMoamEEZ73f0CkXaXp7hrann".to_string()),
            max_queue_depth: 128,
            queue_wait_timeout_ms: 30_000,
            node_probe_interval_secs: 60,
            ip_echo_url: "https://api.ipify.org?format=json".to_string(),
        }
    }
}

impl AppConfig {
    /// Directory containing all isolated Chromium profile folders.
    pub fn profiles_dir(&self) -> PathBuf {
        self.data_dir.join("profiles")
    }

    /// Path to the bundled SQLite database file.
    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("cage_codex.sqlite")
    }

    /// Path to the DPAPI-protected Vault master key.
    pub fn vault_key_path(&self) -> PathBuf {
        self.data_dir.join("vault.master.dpapi")
    }

    /// Resolve browser binary path (explicit override, config, or system auto-discovery).
    pub fn resolve_browser_bin(&self, per_profile_override: Option<&str>) -> Option<PathBuf> {
        if let Some(p) = per_profile_override.filter(|s| !s.trim().is_empty()) {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
        if let Some(ref p) = self.browser_bin {
            if p.is_file() {
                return Some(p.clone());
            }
        }
        discover_browser_binary()
    }
}

/// Choose default data directory preferring `J:\cage-codex` when drive J exists,
/// otherwise `<exe_dir>/cage-codex-data` if already created for portable mode,
/// otherwise `%LOCALAPPDATA%\CAGE CODEX\data` (writable when installed via setup).
pub fn default_data_dir() -> PathBuf {
    if let Ok(env_dir) = std::env::var("CAGE_DATA_DIR") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let j_root = Path::new(r"J:\");
    if j_root.exists() {
        return PathBuf::from(r"J:\cage-codex");
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let portable = parent.join("cage-codex-data");
            if portable.is_dir() {
                return portable;
            }
        }
    }
    #[cfg(windows)]
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local_app_data)
            .join("CAGE CODEX")
            .join("data");
    }
    #[cfg(not(windows))]
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("cage-codex");
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/cage-codex");
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            return parent.join("cage-codex-data");
        }
    }
    PathBuf::from("cage-codex-data")
}

/// Discover a real Chromium/Chrome installation on Windows/Unix without bundling redundant copies.
pub fn discover_browser_binary() -> Option<PathBuf> {
    if let Ok(env_bin) = std::env::var("CAGE_BROWSER_BIN") {
        let pb = PathBuf::from(env_bin.trim());
        if pb.is_file() {
            return Some(pb);
        }
    }
    let mut candidates: Vec<PathBuf> = vec![
        PathBuf::from(r"J:\browser\engine\chrome.exe"),
        PathBuf::from(r"C:\browser\engine\chrome.exe"),
        PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
    ];
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        candidates.push(Path::new(&local_app_data).join(r"Google\Chrome\Application\chrome.exe"));
        candidates.push(Path::new(&local_app_data).join(r"Chromium\Application\chrome.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}
