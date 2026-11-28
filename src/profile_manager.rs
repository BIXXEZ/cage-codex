use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::cdp;
use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{
    AppEvent, CageProfile, CreateProfileRequest, ProfileEnvConfig, ProfileRuntimeStatus,
    SessionStatus, StorageSummary, UpdateProfileRequest,
};
use crate::node_manager::NodeManager;

/// Ephemeral cache subdirectories inside a Chromium user-data-dir that can be pruned
/// safely on shutdown WITHOUT touching cookies, passwords, history, or web storage.
const EPHEMERAL_ROOT_DIRS: &[&str] = &[
    "GrShaderCache",
    "ShaderCache",
    "GraphiteDawnCache",
    "component_crx_cache",
    "WasmTtsEngine",
    "OnDeviceHeadSuggestModel",
    "Crashpad",
];

const EPHEMERAL_DEFAULT_DIRS: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnWebGPUCache",
    "DawnGraphiteCache",
    "Service Worker\\CacheStorage",
    "Service Worker\\ScriptCache",
];

/// Manages browser profiles, Chromium launch/shutdown lifecycle, and disk budget hygiene.
#[derive(Clone)]
pub struct ProfileManager {
    db: Database,
    cfg: AppConfig,
    nodes: NodeManager,
    children: Arc<Mutex<std::collections::HashMap<String, Child>>>,
}

impl ProfileManager {
    pub fn new(db: Database, cfg: AppConfig, nodes: NodeManager) -> Self {
        Self {
            db,
            cfg,
            nodes,
            children: Arc::new(Mutex::new(std::collections::HashMap::new())),
        }
    }

    /// Create a persistent isolated browser cage profile.
    pub fn create_profile(&self, req: CreateProfileRequest) -> Result<CageProfile> {
        let display = req.display_name.trim();
        if display.is_empty() {
            bail!("display_name cannot be empty");
        }
        let existing = self.db.list_profiles()?;
        let base_slug = sanitize_slug(req.slug.as_deref().unwrap_or(display));
        let mut slug = base_slug.clone();
        let mut idx = 2usize;
        while existing.iter().any(|p| p.slug == slug) {
            slug = format!("{base_slug}-{idx}");
            idx += 1;
        }

        let used_cdp: HashSet<u16> = existing.iter().map(|p| p.cdp_port).collect();
        let used_fwd: HashSet<u16> = existing.iter().map(|p| p.local_fwd_port).collect();
        let cdp_port = allocate_port(self.cfg.cdp_port_start, self.cfg.cdp_port_end, &used_cdp)?;
        let fwd_port = allocate_port(self.cfg.fwd_port_start, self.cfg.fwd_port_end, &used_fwd)?;

        let profile_dir = self.cfg.profiles_dir().join(&slug);
        let codex_home_dir = profile_dir.join("codex_home");
        fs::create_dir_all(&profile_dir)
            .with_context(|| format!("create profile dir {}", profile_dir.display()))?;
        fs::create_dir_all(&codex_home_dir)
            .with_context(|| format!("create isolated codex_home {}", codex_home_dir.display()))?;

        let id = format!("cage_{}", Uuid::new_v4().simple());
        let device_id = Uuid::new_v4().to_string();
        let now = Database::now_iso();
        let mut env_config = req.env_config;
        if req.inherit_node_env.unwrap_or(true) {
            if let Some(ref nid) = req.primary_node_id {
                if let Ok(Some((node, _))) = self.db.get_node(nid) {
                    apply_node_env_inheritance(&mut env_config, &node);
                }
            }
        }

        let profile = CageProfile {
            id,
            slug,
            display_name: display.to_string(),
            data_dir: profile_dir.to_string_lossy().to_string(),
            codex_home_dir: codex_home_dir.to_string_lossy().to_string(),
            device_id,
            cdp_port,
            local_fwd_port: fwd_port,
            primary_node_id: req.primary_node_id.clone(),
            active_node_id: req.primary_node_id,
            backup_node_ids: req.backup_node_ids,
            env_config,
            is_caged: req.is_caged.unwrap_or(true),
            runtime_status: ProfileRuntimeStatus::Stopped,
            browser_pid: None,
            session_status: SessionStatus::Unknown,
            session_note: None,
            session_timer_until: None,
            last_diag_id: None,
            disk_bytes: dir_size_bytes(&profile_dir),
            created_at: now.clone(),
            updated_at: now,
        };

        if profile.is_caged {
            let _ = ensure_chromium_locale_prefs(&profile_dir, &profile.env_config);
        }
        write_isolated_codex_config(&profile, &self.cfg)?;
        write_profile_manifest(&profile)?;
        self.db.insert_profile(&profile)?;
        Ok(profile)
    }

    pub fn list_profiles(&self) -> Result<Vec<CageProfile>> {
        self.db.list_profiles()
    }

    pub fn get_profile(&self, id_or_slug: &str) -> Result<Option<CageProfile>> {
        self.db.get_profile(id_or_slug)
    }

    pub fn update_profile(&self, id: &str, req: UpdateProfileRequest) -> Result<CageProfile> {
        let current = self
            .db
            .get_profile(id)?
            .with_context(|| format!("profile not found: {id}"))?;
        let display_name = req.display_name.unwrap_or(current.display_name);
        let primary_node_id = match req.primary_node_id {
            Some(opt) => opt.filter(|s| !s.trim().is_empty()),
            None => current.primary_node_id.clone(),
        };
        let node_changed = primary_node_id.is_some()
            && primary_node_id.as_deref() != current.primary_node_id.as_deref();
        let backup_node_ids = req.backup_node_ids.unwrap_or(current.backup_node_ids);
        let is_caged = req.is_caged.unwrap_or(current.is_caged);
        let mut env_config = req.env_config.unwrap_or(current.env_config);
        let should_inherit = req.inherit_node_env.unwrap_or(node_changed);
        if should_inherit {
            if let Some(ref nid) = primary_node_id {
                if let Ok(Some((node, _))) = self.db.get_node(nid) {
                    apply_node_env_inheritance(&mut env_config, &node);
                }
            }
        }
        self.db.update_profile_config(
            &current.id,
            &display_name,
            primary_node_id.as_deref(),
            &backup_node_ids,
            &env_config,
            is_caged,
        )?;
        let updated = self
            .db
            .get_profile(&current.id)?
            .context("profile missing after update")?;
        if updated.is_caged {
            let _ = ensure_chromium_locale_prefs(Path::new(&updated.data_dir), &updated.env_config);
        }
        write_profile_manifest(&updated)?;
        Ok(updated)
    }

    pub async fn delete_profile(&self, id: &str, purge_disk: bool) -> Result<bool> {
        let Some(prof) = self.db.get_profile(id)? else {
            return Ok(false);
        };
        let _ = self.stop_profile(&prof.id).await;
        let deleted = self.db.delete_profile(&prof.id)?;
        if deleted && purge_disk {
            let p = PathBuf::from(&prof.data_dir);
            if p.exists() {
                let _ = fs::remove_dir_all(p);
            }
        }
        Ok(deleted)
    }

    /// Launch the isolated real Chromium instance for `cage_id`, starting its dedicated
    /// proxy forwarder first and applying regional CDP overrides.
    pub async fn launch_profile(&self, cage_id: &str) -> Result<CageProfile> {
        let prof = self
            .db
            .get_profile(cage_id)?
            .with_context(|| format!("profile not found: {cage_id}"))?;

        if !prof.is_caged {
            bail!(
                "Profile '{}' is a Direct (non-caged) account. Move it into a Cage first to launch KC Browser.",
                prof.display_name
            );
        }

        if cdp::cdp_up(prof.cdp_port).await {
            self.nodes
                .ensure_forwarder_for_port(prof.local_fwd_port, prof.active_node_id.as_deref())
                .await?;
            self.db.update_profile_runtime(
                &prof.id,
                ProfileRuntimeStatus::Running,
                prof.browser_pid,
                prof.active_node_id.as_deref(),
                Some(dir_size_bytes(Path::new(&prof.data_dir))),
            )?;
            return self.db.get_profile(&prof.id)?.context("missing profile");
        }

        let browser_bin = self
            .cfg
            .resolve_browser_bin(prof.env_config.custom_browser_bin.as_deref())
            .context("no real Chromium/Chrome binary found (set CAGE_BROWSER_BIN or install Chrome)")?;

        self.db.update_profile_runtime(
            &prof.id,
            ProfileRuntimeStatus::Starting,
            None,
            None,
            None,
        )?;

        let active_node_id = match self.nodes.ensure_active_node_for_cage(&prof).await {
            Ok(nid) => nid,
            Err(e) => {
                self.db.update_profile_runtime(
                    &prof.id,
                    ProfileRuntimeStatus::Error,
                    None,
                    None,
                    None,
                )?;
                return Err(e);
            }
        };

        let initial_url = if prof.env_config.open_diagnostics_on_launch {
            format!(
                "http://{}:{}/diag/{}",
                self.cfg.bind_host, self.cfg.listen_port, prof.id
            )
        } else {
            "about:blank".to_string()
        };

        let _ = ensure_chromium_locale_prefs(Path::new(&prof.data_dir), &prof.env_config);
        let args = self.build_chromium_args(&prof, &initial_url);
        let child = spawn_chromium(&browser_bin, &args, &prof.env_config)?;
        let pid = child.id();
        {
            let mut map = self.children.lock().await;
            map.insert(prof.id.clone(), child);
        }

        let mut up = false;
        for _ in 0..45 {
            tokio::time::sleep(Duration::from_millis(400)).await;
            if cdp::cdp_up(prof.cdp_port).await {
                up = true;
                break;
            }
        }
        if !up {
            self.db.update_profile_runtime(
                &prof.id,
                ProfileRuntimeStatus::Error,
                Some(pid),
                active_node_id.as_deref(),
                None,
            )?;
            bail!("Chromium CDP port {} did not become ready", prof.cdp_port);
        }

        let _ = cdp::apply_emulation_to_pages(prof.cdp_port, &prof.env_config).await;

        let bytes = dir_size_bytes(Path::new(&prof.data_dir));
        self.db.update_profile_runtime(
            &prof.id,
            ProfileRuntimeStatus::Running,
            Some(pid),
            active_node_id.as_deref(),
            Some(bytes),
        )?;
        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: "INFO".to_string(),
            module: "profile_manager".to_string(),
            cage_id: Some(prof.id.clone()),
            binding_id: None,
            message: format!("Launched {} (PID {pid}, CDP {})", prof.slug, prof.cdp_port),
            created_at: Database::now_iso(),
        });

        self.db.get_profile(&prof.id)?.context("missing profile")
    }

    /// Gracefully shut down the browser via CDP `Browser.close` (preserving cookies/history/logins),
    /// prune only ephemeral cache folders, and stop the forwarder if idle.
    pub async fn stop_profile(&self, cage_id: &str) -> Result<CageProfile> {
        let prof = self
            .db
            .get_profile(cage_id)?
            .with_context(|| format!("profile not found: {cage_id}"))?;

        self.db.update_profile_runtime(
            &prof.id,
            ProfileRuntimeStatus::Stopping,
            prof.browser_pid,
            None,
            None,
        )?;

        if cdp::cdp_up(prof.cdp_port).await {
            let _ = cdp::browser_close(prof.cdp_port).await;
            for _ in 0..30 {
                tokio::time::sleep(Duration::from_millis(300)).await;
                if !cdp::cdp_up(prof.cdp_port).await {
                    break;
                }
            }
        }

        // Wait briefly for child process handle to finish flushing SQLite files.
        let maybe_child = {
            let mut map = self.children.lock().await;
            map.remove(&prof.id)
        };
        if let Some(mut child) = maybe_child {
            for _ in 0..20 {
                if let Ok(Some(_)) = child.try_wait() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            let _ = child.kill();
            let _ = child.wait();
        }

        if self.cfg.prune_caches_on_stop {
            let _ = prune_ephemeral_caches(Path::new(&prof.data_dir));
        }

        let bytes = dir_size_bytes(Path::new(&prof.data_dir));
        self.db.update_profile_runtime(
            &prof.id,
            ProfileRuntimeStatus::Stopped,
            None,
            None,
            Some(bytes),
        )?;

        self.db.get_profile(&prof.id)?.context("missing profile")
    }

    /// Detect manually closed KC Browser / Chrome processes and reconcile runtime status + disk bytes.
    pub async fn reconcile_exited_browsers(&self) -> bool {
        let Ok(profs) = self.db.list_profiles() else {
            return false;
        };
        let mut changed = false;
        for p in profs {
            if !p.is_caged || p.runtime_status != ProfileRuntimeStatus::Running {
                continue;
            }
            let exited = {
                let mut map = self.children.lock().await;
                if let Some(child) = map.get_mut(&p.id) {
                    match child.try_wait() {
                        Ok(Some(_)) => {
                            map.remove(&p.id);
                            true
                        }
                        Ok(None) => false,
                        Err(_) => false,
                    }
                } else {
                    !cdp::cdp_up(p.cdp_port).await
                }
            };
            if exited && !cdp::cdp_up(p.cdp_port).await {
                if self.cfg.prune_caches_on_stop {
                    let _ = prune_ephemeral_caches(Path::new(&p.data_dir));
                }
                let bytes = dir_size_bytes(Path::new(&p.data_dir));
                let _ = self.db.update_profile_runtime(
                    &p.id,
                    ProfileRuntimeStatus::Stopped,
                    None,
                    None,
                    Some(bytes),
                );
                changed = true;
            }
        }
        changed
    }

    /// Manually trigger ephemeral cache hygiene on a stopped profile.
    pub fn cleanup_profile_cache(&self, cage_id: &str) -> Result<u64> {
        let prof = self
            .db
            .get_profile(cage_id)?
            .with_context(|| format!("profile not found: {cage_id}"))?;
        if prof.runtime_status == ProfileRuntimeStatus::Running {
            bail!("stop profile before pruning caches");
        }
        let freed = prune_ephemeral_caches(Path::new(&prof.data_dir))?;
        let after = dir_size_bytes(Path::new(&prof.data_dir));
        self.db.update_profile_runtime(
            &prof.id,
            prof.runtime_status,
            None,
            None,
            Some(after),
        )?;
        Ok(freed)
    }

    /// Compute disk footprint across browser engine, all profiles, and SQLite database.
    pub fn storage_summary(&self) -> Result<StorageSummary> {
        let profiles = self.db.list_profiles()?;
        let browser_bin = self.cfg.resolve_browser_bin(None);
        let engine_bytes = browser_bin
            .as_ref()
            .and_then(|p| p.parent())
            .map(dir_size_bytes)
            .unwrap_or(0);

        let mut profiles_total = 0u64;
        let mut per_profile = Vec::with_capacity(profiles.len());
        for p in &profiles {
            let sz = dir_size_bytes(Path::new(&p.data_dir));
            profiles_total = profiles_total.saturating_add(sz);
            per_profile.push((p.id.clone(), p.slug.clone(), sz));
        }
        let db_bytes = fs::metadata(self.cfg.db_path()).map(|m| m.len()).unwrap_or(0);
        let total = engine_bytes.saturating_add(profiles_total).saturating_add(db_bytes);
        let budget = self.cfg.max_total_disk_mb * 1024 * 1024;

        Ok(StorageSummary {
            data_dir: self.cfg.data_dir.to_string_lossy().to_string(),
            browser_bin: browser_bin.map(|p| p.to_string_lossy().to_string()),
            browser_engine_bytes: engine_bytes,
            profiles_total_bytes: profiles_total,
            db_bytes,
            total_footprint_bytes: total,
            budget_bytes: budget,
            within_budget: total <= budget,
            per_profile_bytes: per_profile,
        })
    }

    /// Construct standard Chromium arguments ensuring full browser fidelity, proxy isolation,
    /// WebRTC UDP leak protection, and bounded disk caches (<= 2 GB across 10 profiles).
    pub fn build_chromium_args(&self, prof: &CageProfile, initial_url: &str) -> Vec<String> {
        let env: &ProfileEnvConfig = &prof.env_config;
        let langs_csv = if env.languages.is_empty() {
            crate::control_api::languages_for_locale(&env.lang).join(",")
        } else {
            env.languages.join(",")
        };
        let mut args = vec![
            format!("--remote-debugging-port={}", prof.cdp_port),
            format!("--user-data-dir={}", prof.data_dir),
            "--no-first-run".to_string(),
            "--no-default-browser-check".to_string(),
            "--no-service-autorun".to_string(),
            "--disable-component-update".to_string(),
            "--disable-background-networking".to_string(),
            "--disable-features=Translate,OptimizationHints".to_string(),
            format!("--disk-cache-size={}", self.cfg.disk_cache_size_bytes),
            format!("--media-cache-size={}", self.cfg.media_cache_size_bytes),
            "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".to_string(),
            format!("--lang={}", env.lang),
            format!("--accept-lang={langs_csv}"),
            // Ensure Chromium / KC Browser inherits node locale & timezone from startup (no zh-CN fallback).
            format!("--fp-language={}", env.lang),
            format!("--fp-languages={langs_csv}"),
            format!("--fp-timezone={}", env.timezone),
            format!(
                "--window-size={},{}",
                env.window_width.clamp(800, 3840),
                env.window_height.clamp(600, 2160)
            ),
        ];

        if prof.primary_node_id.is_some() || prof.active_node_id.is_some() {
            args.push(format!("--proxy-server=http://127.0.0.1:{}", prof.local_fwd_port));
        }
        if let Some(ref ua) = env.user_agent_override {
            if !ua.trim().is_empty() {
                args.push(format!("--user-agent={ua}"));
            }
        }
        args.push(initial_url.to_string());
        args
    }
}

fn spawn_chromium(bin: &Path, args: &[String], env: &ProfileEnvConfig) -> Result<Child> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if !env.timezone.trim().is_empty() {
        cmd.env("TZ", env.timezone.trim());
    }
    if !env.lang.trim().is_empty() {
        let posix_lang = format!("{}.UTF-8", env.lang.trim().replace('-', "_"));
        cmd.env("LANG", posix_lang);
    }
    // Strip inherited proxy env vars so Chromium uses strictly its `--proxy-server` flag.
    for var in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "NO_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "no_proxy",
    ] {
        cmd.env_remove(var);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()
        .with_context(|| format!("spawn Chromium binary {}", bin.display()))
}

/// Inherit country, timezone, and language settings from an assigned proxy node.
fn apply_node_env_inheritance(env: &mut ProfileEnvConfig, node: &crate::models::NetworkNode) {
    let cc = if node.country.trim().is_empty() {
        "US".to_string()
    } else {
        node.country.trim().to_ascii_uppercase()
    };
    let (def_tz, def_lang) = crate::control_api::region_defaults(&cc);
    let tz = if node.timezone_expected.trim().is_empty() {
        def_tz.to_string()
    } else {
        node.timezone_expected.trim().to_string()
    };
    let lang = if node.lang_expected.trim().is_empty() {
        def_lang.to_string()
    } else {
        node.lang_expected.trim().to_string()
    };
    env.country = cc;
    env.timezone = tz;
    env.lang = lang.clone();
    env.languages = crate::control_api::languages_for_locale(&lang);
}

/// Pre-populate Chromium `Local State` and `Default/Preferences` intl settings so
/// Chromium / KC Browser starts in the node's language cleanly instead of defaulting to zh-CN.
fn ensure_chromium_locale_prefs(profile_dir: &Path, env: &ProfileEnvConfig) -> Result<()> {
    fs::create_dir_all(profile_dir)?;
    let default_dir = profile_dir.join("Default");
    fs::create_dir_all(&default_dir)?;

    let langs_csv = if env.languages.is_empty() {
        crate::control_api::languages_for_locale(&env.lang).join(",")
    } else {
        env.languages.join(",")
    };

    let local_state_path = profile_dir.join("Local State");
    let mut local_state: serde_json::Value = fs::read_to_string(&local_state_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(obj) = local_state.as_object_mut() {
        let intl = obj
            .entry("intl")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(intl_obj) = intl.as_object_mut() {
            intl_obj.insert("app_locale".to_string(), serde_json::json!(env.lang));
        }
    }
    let _ = fs::write(&local_state_path, serde_json::to_string_pretty(&local_state)?);

    let prefs_path = default_dir.join("Preferences");
    let mut prefs: serde_json::Value = fs::read_to_string(&prefs_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(obj) = prefs.as_object_mut() {
        let intl = obj
            .entry("intl")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(intl_obj) = intl.as_object_mut() {
            intl_obj.insert("accept_languages".to_string(), serde_json::json!(langs_csv));
            intl_obj.insert("selected_languages".to_string(), serde_json::json!(langs_csv));
        }
        let tr = obj
            .entry("translate")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(tr_obj) = tr.as_object_mut() {
            tr_obj.insert("enabled".to_string(), serde_json::json!(false));
        }
    }
    let _ = fs::write(&prefs_path, serde_json::to_string_pretty(&prefs)?);
    Ok(())
}

/// Remove only ephemeral Chromium cache directories & metrics blobs while keeping all session
/// cookies, logins, history, local storage, and extensions completely intact.
pub fn prune_ephemeral_caches(profile_dir: &Path) -> Result<u64> {
    let mut freed = 0u64;
    if !profile_dir.exists() {
        return Ok(0);
    }
    for rel in EPHEMERAL_ROOT_DIRS {
        let p = profile_dir.join(rel);
        if p.exists() {
            freed += dir_size_bytes(&p);
            let _ = fs::remove_dir_all(&p);
        }
    }
    let def = profile_dir.join("Default");
    if def.exists() {
        for rel in EPHEMERAL_DEFAULT_DIRS {
            let p = def.join(rel);
            if p.exists() {
                freed += dir_size_bytes(&p);
                let _ = fs::remove_dir_all(&p);
            }
        }
    }
    if let Ok(entries) = fs::read_dir(profile_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s.starts_with("BrowserMetrics") && s.ends_with(".pma") {
                if let Ok(m) = entry.metadata() {
                    freed += m.len();
                }
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    Ok(freed)
}

pub fn dir_size_bytes(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(p);
            } else {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

fn write_isolated_codex_config(p: &CageProfile, cfg: &AppConfig) -> Result<()> {
    if p.codex_home_dir.is_empty() {
        return Ok(());
    }
    let home = Path::new(&p.codex_home_dir);
    fs::create_dir_all(home)?;
    let toml_path = home.join("config.toml");
    if !toml_path.exists() {
        let base_url = format!("http://{}:{}/v1", cfg.bind_host, cfg.listen_port);
        let content = format!(
            "# Auto-generated isolated CAGE CODEX profile workspace\nmodel_provider = \"cage\"\n\n[model_providers.cage]\nname = \"CAGE CODEX ({})\"\nbase_url = \"{}\"\nwire_api = \"responses\"\nenv_key = \"OPENAI_API_KEY\"\n",
            p.slug, base_url
        );
        fs::write(toml_path, content)?;
    }
    Ok(())
}

fn write_profile_manifest(p: &CageProfile) -> Result<()> {
    let manifest_path = Path::new(&p.data_dir).join("cage_profile.json");
    if let Some(parent) = manifest_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(p)?;
    fs::write(manifest_path, body)?;
    Ok(())
}

fn allocate_port(start: u16, end: u16, used: &HashSet<u16>) -> Result<u16> {
    for port in start..=end {
        if used.contains(&port) {
            continue;
        }
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Ok(port);
        }
    }
    bail!("no free port available in range {start}..={end}");
}

fn sanitize_slug(raw: &str) -> String {
    let out: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "cage-profile".to_string()
    } else {
        trimmed
    }
}
