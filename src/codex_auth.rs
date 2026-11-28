use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{Duration as ChronoDuration, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

use crate::cdp;
use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{
    AppEvent, AuthType, CodexBinding, CreateProfileRequest, ImportAuthJsonRequest,
    LocalCliAuthStatus, ProfileEnvConfig, QuotaSnapshot, SchedulerState, SessionStatus,
    VaultSecretPayload,
};
use crate::node_manager::NodeManager;
use crate::profile_manager::ProfileManager;
use crate::redact::redact_secrets;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Live status of an in-progress interactive Codex OAuth authorization flow.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthFlowStatus {
    pub flow_id: String,
    pub cage_id: String,
    pub state: String, // "pending" | "completed" | "failed"
    pub auth_url: String,
    pub binding_id: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
struct TokenEndpointResponse {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_in: Option<i64>,
}

/// Manages Codex OAuth PKCE flows, API key bindings, and single-flight token refresh
/// routed strictly through each cage's dedicated local proxy forwarder.
#[derive(Clone)]
pub struct CodexAuthManager {
    db: Database,
    cfg: AppConfig,
    profiles: ProfileManager,
    nodes: NodeManager,
    oauth_port_lock: Arc<Mutex<()>>,
    active_cancel: Arc<Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
    refresh_locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
    flows: Arc<RwLock<HashMap<String, OAuthFlowStatus>>>,
}

impl CodexAuthManager {
    pub fn new(db: Database, cfg: AppConfig, profiles: ProfileManager, nodes: NodeManager) -> Self {
        Self {
            db,
            cfg,
            profiles,
            nodes,
            oauth_port_lock: Arc::new(Mutex::new(())),
            active_cancel: Arc::new(Mutex::new(None)),
            refresh_locks: Arc::new(Mutex::new(HashMap::new())),
            flows: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Build a reqwest client pinned strictly to the cage's local proxy forwarder (if a node is assigned).
    pub fn client_for_cage(&self, cage_id: &str) -> Result<reqwest::Client> {
        let prof = self
            .db
            .get_profile(cage_id)?
            .with_context(|| format!("cage not found: {cage_id}"))?;
        let mut builder = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .connect_timeout(Duration::from_secs(12));
        if prof.primary_node_id.is_some() || prof.active_node_id.is_some() {
            let proxy_url = format!("http://127.0.0.1:{}", prof.local_fwd_port);
            builder = builder.proxy(reqwest::Proxy::all(&proxy_url)?);
        }
        builder.build().map_err(Into::into)
    }

    /// Attach and validate an official OpenAI Platform API Key for `cage_id`.
    pub async fn attach_api_key(
        &self,
        cage_id: &str,
        account_label: String,
        api_key: String,
        organization: Option<String>,
        concurrency_limit: Option<u32>,
        pool_eligible: Option<bool>,
    ) -> Result<CodexBinding> {
        let trimmed = api_key.trim().to_string();
        if trimmed.is_empty() {
            bail!("api_key cannot be empty");
        }
        let prof = self
            .db
            .get_profile(cage_id)?
            .with_context(|| format!("cage not found: {cage_id}"))?;

        // Ensure shared local proxy forwarder is running before validation probe.
        self.nodes
            .ensure_forwarder_for_port(prof.local_fwd_port, prof.active_node_id.as_deref())
            .await?;

        let client = self.client_for_cage(&prof.id)?;
        let url = format!("{}/models", self.cfg.openai_api_base.trim_end_matches('/'));
        let mut req = client.get(&url).bearer_auth(&trimmed);
        if let Some(ref org) = organization {
            if !org.trim().is_empty() {
                req = req.header("OpenAI-Organization", org.trim());
            }
        }
        let resp = req.send().await.context("validate API key through cage proxy")?;
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            bail!("API key validation failed ({status}): {}", redact_secrets(&txt));
        }

        let binding_id = format!("bind_{}", Uuid::new_v4().simple());
        let secret_id = format!("sec_bind_{}", Uuid::new_v4().simple());
        self.db.put_secret(
            &secret_id,
            "codex_api_key",
            &VaultSecretPayload::ApiKey {
                api_key: trimmed,
                organization,
            },
        )?;

        let now = Database::now_iso();
        let binding = CodexBinding {
            id: binding_id,
            cage_id: prof.id.clone(),
            auth_type: AuthType::ApiKey,
            account_label: if account_label.trim().is_empty() {
                format!("{} (API Key)", prof.slug)
            } else {
                account_label.trim().to_string()
            },
            plan: "API".to_string(),
            chatgpt_account_id: None,
            email: None,
            token_expires_at: None,
            last_refresh_at: None,
            scheduler_state: SchedulerState::Ready,
            cooldown_until: None,
            concurrency_limit: concurrency_limit.unwrap_or(4).max(1),
            active_requests: 0,
            fail_streak: 0,
            pool_eligible: pool_eligible.unwrap_or(true),
            last_error: None,
            created_at: now.clone(),
            updated_at: now,
        };
        self.db.insert_binding(&binding, &secret_id)?;
        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: "INFO".to_string(),
            module: "codex_auth".to_string(),
            cage_id: Some(prof.id),
            binding_id: Some(binding.id.clone()),
            message: format!("Attached official API Key binding {}", binding.account_label),
            created_at: Database::now_iso(),
        });
        Ok(binding)
    }

    /// Start an interactive official Codex OAuth PKCE login inside the cage's isolated Chromium browser.
    pub async fn start_oauth_flow(
        &self,
        cage_id: &str,
        account_label: Option<String>,
        pool_eligible: Option<bool>,
    ) -> Result<OAuthFlowStatus> {
        let prof = self.profiles.launch_profile(cage_id).await?;
        self.spawn_oauth_flow(prof, account_label, pool_eligible, false, false)
            .await
    }

    /// Start an interactive official Codex OAuth PKCE login via the user's own default browser (no KC cage).
    pub async fn start_direct_oauth_flow(
        &self,
        req: crate::models::StartDirectOAuthRequest,
    ) -> Result<OAuthFlowStatus> {
        let label = req
            .account_label
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Direct Codex OAuth".to_string());
        let env_cfg = ProfileEnvConfig::default();
        let prof = self.profiles.create_profile(CreateProfileRequest {
            display_name: label,
            slug: None,
            primary_node_id: req.node_id.filter(|s| !s.trim().is_empty()),
            backup_node_ids: Vec::new(),
            env_config: env_cfg,
            inherit_node_env: Some(true),
            is_caged: Some(false),
        })?;
        self.spawn_oauth_flow(
            prof,
            req.account_label,
            req.pool_eligible,
            true,
            req.open_system_browser.unwrap_or(true),
        )
        .await
    }

    async fn spawn_oauth_flow(
        &self,
        prof: crate::models::CageProfile,
        account_label: Option<String>,
        pool_eligible: Option<bool>,
        use_system_browser: bool,
        open_system_browser: bool,
    ) -> Result<OAuthFlowStatus> {
        let (verifier, challenge) = generate_pkce();
        let state = random_b64_token(24);
        let redirect_uri = format!("http://localhost:{}/auth/callback", self.cfg.oauth_callback_port);

        let mut url = url::Url::parse(&format!(
            "{}/oauth/authorize",
            self.cfg.openai_auth_base.trim_end_matches('/')
        ))?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.cfg.oauth_client_id)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("scope", "openid profile email offline_access")
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("id_token_add_organizations", "true")
            .append_pair("codex_cli_simplified_flow", "true")
            .append_pair("state", &state);

        let auth_url = url.to_string();
        let flow_id = format!("oauth_{}", Uuid::new_v4().simple());
        let initial = OAuthFlowStatus {
            flow_id: flow_id.clone(),
            cage_id: prof.id.clone(),
            state: "pending".to_string(),
            auth_url: auth_url.clone(),
            binding_id: None,
            error: None,
            created_at: Database::now_iso(),
        };
        self.flows.write().await.insert(flow_id.clone(), initial.clone());

        if let Some(prev_tx) = self.active_cancel.lock().await.take() {
            let _ = prev_tx.send(());
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel::<()>();
        *self.active_cancel.lock().await = Some(cancel_tx);

        let mgr = self.clone();
        let label_opt = account_label;
        let flow_c = flow_id.clone();
        let prof_c = prof.clone();
        let auth_url_c = auth_url.clone();

        tokio::spawn(async move {
            let res = mgr
                .execute_oauth_listener(
                    &flow_c,
                    &prof_c,
                    &auth_url_c,
                    &redirect_uri,
                    &verifier,
                    &state,
                    label_opt,
                    pool_eligible.unwrap_or(true),
                    use_system_browser,
                    open_system_browser,
                    cancel_rx,
                )
                .await;

            match res {
                Ok(binding) => {
                    let _ = tokio::time::timeout(
                        Duration::from_secs(6),
                        mgr.check_binding_quota_and_warmup(&binding.id, false, false),
                    )
                    .await;
                    let mut map = mgr.flows.write().await;
                    if let Some(st) = map.get_mut(&flow_c) {
                        st.state = "completed".to_string();
                        st.binding_id = Some(binding.id);
                    }
                }
                Err(e) => {
                    let safe_err = redact_secrets(&e.to_string());
                    let _ = mgr.db.insert_event(&AppEvent {
                        id: format!("ev_{}", Uuid::new_v4().simple()),
                        level: "ERROR".to_string(),
                        module: "codex_auth".to_string(),
                        cage_id: Some(prof_c.id.clone()),
                        binding_id: None,
                        message: format!("OAuth failed for {}: {safe_err}", prof_c.display_name),
                        created_at: Database::now_iso(),
                    });
                    if use_system_browser {
                        let _ = mgr.profiles.delete_profile(&prof_c.id, true).await;
                    }
                    let mut map = mgr.flows.write().await;
                    if let Some(st) = map.get_mut(&flow_c) {
                        st.state = "failed".to_string();
                        st.error = Some(safe_err);
                    }
                }
            }
        });

        Ok(initial)
    }

    pub async fn get_oauth_status(&self, flow_id: &str) -> Option<OAuthFlowStatus> {
        self.flows.read().await.get(flow_id).cloned()
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_oauth_listener(
        &self,
        _flow_id: &str,
        prof: &crate::models::CageProfile,
        auth_url: &str,
        redirect_uri: &str,
        code_verifier: &str,
        expected_state: &str,
        account_label: Option<String>,
        pool_eligible: bool,
        use_system_browser: bool,
        open_system_browser: bool,
        mut cancel_rx: tokio::sync::oneshot::Receiver<()>,
    ) -> Result<CodexBinding> {
        // Serialize use of the fixed localhost OAuth callback port so profiles never collide.
        let _guard = self.oauth_port_lock.lock().await;
        let listener = TcpListener::bind(("127.0.0.1", self.cfg.oauth_callback_port))
            .await
            .with_context(|| format!("bind OAuth callback 127.0.0.1:{}", self.cfg.oauth_callback_port))?;

        if use_system_browser {
            if open_system_browser {
                open_url_in_default_browser(auth_url);
            }
        } else {
            // Open the authorization URL strictly inside THIS cage's Chromium window.
            cdp::open_url_in_browser(prof.cdp_port, auth_url)
                .await
                .context("open OAuth URL in cage Chromium")?;
        }

        let code = tokio::time::timeout(Duration::from_secs(300), async {
            loop {
                let accept_res = tokio::select! {
                    _ = &mut cancel_rx => {
                        bail!("OAuth login replaced by a newer attempt");
                    }
                    res = listener.accept() => res,
                };
                let (mut stream, _) = accept_res?;
                let mut buf = vec![0u8; 8192];
                let n = stream.read(&mut buf).await?;
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let first_line = req_str.lines().next().unwrap_or("");
                let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                if !path.starts_with("/auth/callback") {
                    let _ = stream
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
                        .await;
                    continue;
                }
                let full = format!("http://localhost{path}");
                let parsed = url::Url::parse(&full)?;
                let params: HashMap<String, String> = parsed.query_pairs().into_owned().collect();

                if let Some(err) = params.get("error") {
                    let desc = params.get("error_description").cloned().unwrap_or_default();
                    let html = format!("<html><body><h2>Authorization failed: {err}</h2><p>{desc}</p></body></html>");
                    let resp = format!("HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", html.len(), html);
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.shutdown().await;
                    bail!("OAuth authorization denied: {err} {desc}");
                }

                let got_state = params.get("state").map(|s| s.as_str()).unwrap_or("");
                if got_state != expected_state {
                    let _ = stream
                        .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    let _ = stream.shutdown().await;
                    continue;
                }

                let code = params.get("code").cloned().context("callback missing code")?;
                let html = "<html><body style='font-family:sans-serif;background:#0d1117;color:#e6edf3;padding:32px'><h2>CAGE CODEX Authorization Complete</h2><p>You can close this tab and return to CAGE CODEX.</p></body></html>";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    html.len(),
                    html
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.shutdown().await;
                return Ok::<String, anyhow::Error>(code);
            }
        })
        .await
        .context("OAuth callback timed out after 5 minutes")??;

        drop(listener);
        *self.active_cancel.lock().await = None;

        // Exchange code for tokens THROUGH this cage's shared proxy forwarder (if a node is assigned).
        if let Some(ref nid) = prof.active_node_id.as_ref().or(prof.primary_node_id.as_ref()) {
            self.nodes
                .ensure_forwarder_for_port(prof.local_fwd_port, Some(nid.as_str()))
                .await?;
        }
        let client = self.client_for_cage(&prof.id)?;
        let token_url = format!("{}/oauth/token", self.cfg.openai_auth_base.trim_end_matches('/'));
        let resp = client
            .post(&token_url)
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", redirect_uri),
                ("client_id", self.cfg.oauth_client_id.as_str()),
                ("code_verifier", code_verifier),
            ])
            .send()
            .await
            .context("exchange OAuth code via cage proxy")?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            bail!("OAuth token exchange failed ({st}): {}", redact_secrets(&txt));
        }

        let tok: TokenEndpointResponse = resp.json().await?;
        let refresh_token = tok
            .refresh_token
            .filter(|s| !s.is_empty())
            .context("OAuth response missing refresh_token")?;

        let (email, chatgpt_account_id, plan) = extract_jwt_identity(
            tok.id_token.as_deref().unwrap_or(&tok.access_token),
        );
        let expires_at = tok.expires_in.map(|secs| {
            (Utc::now() + ChronoDuration::seconds(secs.max(60))).to_rfc3339()
        });

        let binding_id = format!("bind_{}", Uuid::new_v4().simple());
        let secret_id = format!("sec_bind_{}", Uuid::new_v4().simple());
        self.db.put_secret(
            &secret_id,
            "codex_oauth",
            &VaultSecretPayload::OAuthTokens {
                access_token: tok.access_token,
                refresh_token,
                id_token: tok.id_token,
                chatgpt_account_id: chatgpt_account_id.clone(),
                email: email.clone(),
            },
        )?;

        let label = account_label
            .filter(|s| !s.trim().is_empty())
            .or_else(|| email.clone())
            .unwrap_or_else(|| format!("{} (Codex OAuth)", prof.slug));

        if use_system_browser && prof.display_name == "Direct Codex OAuth" && email.is_some() {
            let _ = self.db.update_profile_config(
                &prof.id,
                email.as_deref().unwrap_or(&label),
                prof.primary_node_id.as_deref(),
                &prof.backup_node_ids,
                &prof.env_config,
                prof.is_caged,
            );
        }

        let now = Database::now_iso();
        let binding = CodexBinding {
            id: binding_id,
            cage_id: prof.id.clone(),
            auth_type: AuthType::Oauth,
            account_label: label,
            plan,
            chatgpt_account_id,
            email,
            token_expires_at: expires_at,
            last_refresh_at: Some(now.clone()),
            scheduler_state: SchedulerState::Ready,
            cooldown_until: None,
            concurrency_limit: 2,
            active_requests: 0,
            fail_streak: 0,
            pool_eligible,
            last_error: None,
            created_at: now.clone(),
            updated_at: now,
        };
        self.db.insert_binding(&binding, &secret_id)?;
        let _ = self
            .db
            .update_profile_session(&prof.id, SessionStatus::Active, None, None);
        if !prof.codex_home_dir.is_empty() {
            let _ = self.write_auth_json_to_dir(&binding.id, Path::new(&prof.codex_home_dir));
        }
        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: "INFO".to_string(),
            module: "codex_auth".to_string(),
            cage_id: Some(prof.id.clone()),
            binding_id: Some(binding.id.clone()),
            message: format!("Linked Codex OAuth binding {} in {}", binding.account_label, prof.slug),
            created_at: Database::now_iso(),
        });

        Ok(binding)
    }

    /// Single-flight OAuth token refresh through the cage's dedicated proxy forwarder.
    pub async fn refresh_oauth_binding(&self, binding_id: &str) -> Result<VaultSecretPayload> {
        self.refresh_oauth_binding_inner(binding_id, true).await
    }

    async fn refresh_oauth_binding_inner(
        &self,
        binding_id: &str,
        force: bool,
    ) -> Result<VaultSecretPayload> {
        let lock = {
            let mut map = self.refresh_locks.lock().await;
            map.entry(binding_id.to_string())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        let _guard = lock.lock().await;

        let (binding, secret_id) = self
            .db
            .get_binding_with_secret_id(binding_id)?
            .with_context(|| format!("binding not found: {binding_id}"))?;
        if binding.auth_type != AuthType::Oauth {
            return self
                .db
                .get_secret(&secret_id)?
                .context("missing API key secret");
        }
        if !force && !is_token_expiring_soon(binding.token_expires_at.as_deref()) {
            return self
                .db
                .get_secret(&secret_id)?
                .context("missing OAuth secret in Vault");
        }

        let current_secret = self
            .db
            .get_secret(&secret_id)?
            .context("missing OAuth secret in Vault")?;
        let (refresh_token, prev_id_token, prev_acct, prev_email) = match current_secret {
            VaultSecretPayload::OAuthTokens {
                refresh_token,
                id_token,
                chatgpt_account_id,
                email,
                ..
            } => (refresh_token, id_token, chatgpt_account_id, email),
            _ => bail!("invalid secret kind for OAuth binding"),
        };

        let conn_cfg = self
            .db
            .get_connection_settings(&self.cfg)
            .unwrap_or_else(|_| crate::models::ConnectionSettings::from_app_config(&self.cfg));
        if let Ok(Some(prof)) = self.db.get_profile(&binding.cage_id) {
            if let Some(ref nid) = prof.active_node_id.as_ref().or(prof.primary_node_id.as_ref()) {
                let _ = self
                    .nodes
                    .ensure_forwarder_for_port(prof.local_fwd_port, Some(nid.as_str()))
                    .await;
            }
        }
        let client = self.client_for_cage(&binding.cage_id)?;
        let token_url = format!("{}/oauth/token", conn_cfg.openai_auth_base.trim_end_matches('/'));
        let resp = client
            .post(&token_url)
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token.as_str()),
                ("client_id", conn_cfg.oauth_client_id.as_str()),
            ])
            .send()
            .await
            .context("OAuth refresh HTTP error")?;

        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            let msg = format!("OAuth refresh failed ({st}): {}", redact_secrets(&txt));
            if st.as_u16() == 400 || st.as_u16() == 401 {
                let _ = self.db.update_binding_state(
                    &binding.id,
                    SchedulerState::AuthRequired,
                    None,
                    binding.fail_streak + 1,
                    Some(&msg),
                );
            }
            bail!("{msg}");
        }

        let tok: TokenEndpointResponse = resp.json().await?;
        let next_refresh = tok.refresh_token.unwrap_or(refresh_token);
        let next_id_token = tok.id_token.or(prev_id_token);
        let next_expires = tok
            .expires_in
            .map(|s| (Utc::now() + ChronoDuration::seconds(s.max(60))).to_rfc3339());
        let now = Database::now_iso();

        let next_secret = VaultSecretPayload::OAuthTokens {
            access_token: tok.access_token,
            refresh_token: next_refresh,
            id_token: next_id_token,
            chatgpt_account_id: prev_acct,
            email: prev_email,
        };
        self.db.put_secret(&secret_id, "codex_oauth", &next_secret)?;
        self.db
            .update_binding_token_meta(&binding.id, next_expires.as_deref(), Some(&now))?;
        self.db
            .update_binding_state(&binding.id, SchedulerState::Ready, None, 0, None)?;
        if conn_cfg.codex_auto_sync_cli_auth {
            if let Ok(Some(prof)) = self.db.get_profile(&binding.cage_id) {
                if !prof.codex_home_dir.is_empty() {
                    let _ = self.write_auth_json_to_dir(&binding.id, Path::new(&prof.codex_home_dir));
                }
            }
        }

        Ok(next_secret)
    }

    /// Return fresh credentials for a binding, refreshing OAuth token proactively if < 120s left.
    pub async fn get_usable_secret(&self, binding_id: &str) -> Result<(CodexBinding, VaultSecretPayload)> {
        let (binding, secret_id) = self
            .db
            .get_binding_with_secret_id(binding_id)?
            .with_context(|| format!("binding not found: {binding_id}"))?;

        if binding.auth_type == AuthType::Oauth && is_token_expiring_soon(binding.token_expires_at.as_deref()) {
            let refreshed = self.refresh_oauth_binding_inner(&binding.id, false).await?;
            let updated = self
                .db
                .get_binding_with_secret_id(&binding.id)?
                .context("binding missing after refresh")?
                .0;
            return Ok((updated, refreshed));
        }

        let sec = self
            .db
            .get_secret(&secret_id)?
            .context("secret missing from DPAPI Vault")?;
        Ok((binding, sec))
    }

    /// Resolve the host CLI/Desktop Codex home directory (`CODEX_HOME` or `%USERPROFILE%\.codex`).
    pub fn host_codex_home() -> PathBuf {
        if let Ok(v) = std::env::var("CODEX_HOME") {
            let t = v.trim();
            if !t.is_empty() {
                return PathBuf::from(t);
            }
        }
        if let Ok(up) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            return Path::new(&up).join(".codex");
        }
        PathBuf::from(".codex")
    }

    /// Inspect `~/.codex/auth.json` safely without returning secret token values.
    pub fn inspect_local_cli_auth(&self) -> Result<LocalCliAuthStatus> {
        let home = Self::host_codex_home();
        let path = home.join("auth.json");
        if !path.is_file() {
            return Ok(LocalCliAuthStatus {
                codex_home: home.to_string_lossy().to_string(),
                auth_json_path: path.to_string_lossy().to_string(),
                exists: false,
                auth_mode: None,
                valid_auth_mode: false,
                email: None,
                plan: None,
                chatgpt_account_id: None,
                matched_binding_id: None,
                last_refresh: None,
            });
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let auth_mode = v
            .get("auth_mode")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string());
        let valid_auth_mode = matches!(auth_mode.as_deref(), Some("chatgpt") | Some("apikey"));
        let last_refresh = v
            .get("last_refresh")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string());
        let jwt_opt = v
            .pointer("/tokens/id_token")
            .or_else(|| v.pointer("/tokens/access_token"))
            .and_then(|x| x.as_str());
        let (email, acct_id, plan) = if let Some(jwt) = jwt_opt {
            let (e, a, p) = extract_jwt_identity(jwt);
            let acct = v
                .pointer("/tokens/account_id")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .or(a);
            (e, acct, Some(p))
        } else {
            (None, None, None)
        };

        let bindings = self.db.list_bindings().unwrap_or_default();
        let matched = bindings
            .iter()
            .find(|b| {
                if let (Some(e1), Some(e2)) = (b.email.as_deref(), email.as_deref()) {
                    return e1.eq_ignore_ascii_case(e2);
                }
                if let (Some(a1), Some(a2)) = (b.chatgpt_account_id.as_deref(), acct_id.as_deref()) {
                    return a1 == a2;
                }
                false
            })
            .map(|b| b.id.clone());

        Ok(LocalCliAuthStatus {
            codex_home: home.to_string_lossy().to_string(),
            auth_json_path: path.to_string_lossy().to_string(),
            exists: true,
            auth_mode,
            valid_auth_mode,
            email,
            plan,
            chatgpt_account_id: acct_id,
            matched_binding_id: matched,
            last_refresh,
        })
    }

    /// Write valid Codex CLI `auth.json` (preserving `"auth_mode": "chatgpt"`) into a directory.
    pub fn write_auth_json_to_dir(&self, binding_id: &str, target_dir: &Path) -> Result<PathBuf> {
        let (binding, secret_id) = self
            .db
            .get_binding_with_secret_id(binding_id)?
            .with_context(|| format!("binding not found: {binding_id}"))?;
        let secret = self
            .db
            .get_secret(&secret_id)?
            .context("secret missing from DPAPI Vault")?;

        std::fs::create_dir_all(target_dir)
            .with_context(|| format!("create codex dir {}", target_dir.display()))?;
        let auth_path = target_dir.join("auth.json");
        if auth_path.is_file() {
            let bak = target_dir.join("auth.json.cage.bak");
            let _ = std::fs::copy(&auth_path, &bak);
        }

        let payload = match secret {
            VaultSecretPayload::OAuthTokens {
                access_token,
                refresh_token,
                id_token,
                chatgpt_account_id,
                ..
            } => json!({
                "auth_mode": "chatgpt",
                "OPENAI_API_KEY": Value::Null,
                "last_refresh": binding.last_refresh_at.unwrap_or_else(Database::now_iso),
                "tokens": {
                    "access_token": access_token,
                    "refresh_token": refresh_token,
                    "id_token": id_token,
                    "account_id": chatgpt_account_id.or(binding.chatgpt_account_id),
                }
            }),
            VaultSecretPayload::ApiKey { api_key, .. } => json!({
                "auth_mode": "apikey",
                "OPENAI_API_KEY": api_key,
                "last_refresh": Database::now_iso(),
                "tokens": Value::Null,
            }),
            _ => bail!("unsupported credential payload for CLI auth.json"),
        };

        std::fs::write(&auth_path, serde_json::to_string_pretty(&payload)?)?;
        Ok(auth_path)
    }

    /// Cockpit 1-click CLI switch: write binding credentials into host `~/.codex/auth.json`
    /// (preserving `"auth_mode": "chatgpt"`) AND into the binding's isolated cage `CODEX_HOME`.
    pub async fn activate_binding_for_cli(&self, binding_id: &str) -> Result<LocalCliAuthStatus> {
        let (binding, _) = self
            .db
            .get_binding_with_secret_id(binding_id)?
            .with_context(|| format!("binding not found: {binding_id}"))?;
        if let Some(prof) = self.db.get_profile(&binding.cage_id)? {
            if !prof.codex_home_dir.is_empty() {
                let _ = self.write_auth_json_to_dir(&binding.id, Path::new(&prof.codex_home_dir));
            }
        }
        let host_home = Self::host_codex_home();
        self.write_auth_json_to_dir(&binding.id, &host_home)?;
        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: "INFO".to_string(),
            module: "cockpit_switch".to_string(),
            cage_id: Some(binding.cage_id),
            binding_id: Some(binding.id),
            message: format!("Switched active CLI auth.json to {} ({})", binding.account_label, binding.plan),
            created_at: Database::now_iso(),
        });
        self.inspect_local_cli_auth()
    }

    /// Import a Codex `auth.json` or Cockpit token object into DPAPI Vault + isolated cage profile.
    pub fn import_auth_json(
        &self,
        req: ImportAuthJsonRequest,
        profiles_mgr: &ProfileManager,
    ) -> Result<CodexBinding> {
        let obj = &req.auth_json;
        let api_key_opt = obj
            .get("OPENAI_API_KEY")
            .or_else(|| obj.get("api_key"))
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());

        let tokens_obj = obj.get("tokens").unwrap_or(obj);
        let access_token = tokens_obj
            .get("access_token")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let refresh_token = tokens_obj
            .get("refresh_token")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let id_token = tokens_obj
            .get("id_token")
            .and_then(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let is_oauth = !access_token.is_empty() || !refresh_token.is_empty();
        if !is_oauth && api_key_opt.is_none() {
            bail!("auth_json contains neither OAuth tokens nor OPENAI_API_KEY");
        }

        let (jwt_email, jwt_acct, jwt_plan) = if let Some(ref idt) = id_token {
            extract_jwt_identity(idt)
        } else if !access_token.is_empty() {
            extract_jwt_identity(&access_token)
        } else {
            (None, None, "API".to_string())
        };

        let email = obj
            .get("email")
            .and_then(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or(jwt_email);
        let acct_id = tokens_obj
            .get("account_id")
            .or_else(|| obj.get("chatgpt_account_id"))
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .or(jwt_acct);
        let plan = req
            .plan
            .clone()
            .or_else(|| {
                obj.get("plan_type")
                    .or_else(|| obj.get("plan"))
                    .and_then(|x| x.as_str())
                    .map(|s| match s.trim().to_ascii_lowercase().as_str() {
                        "pro" => "Pro".to_string(),
                        "team" => "Team".to_string(),
                        "business" => "Business".to_string(),
                        "enterprise" => "Enterprise".to_string(),
                        "free" => "Free".to_string(),
                        "api" => "API".to_string(),
                        _ => "Plus".to_string(),
                    })
            })
            .unwrap_or(jwt_plan);

        let label = req
            .account_label
            .filter(|s| !s.trim().is_empty())
            .or_else(|| email.clone())
            .unwrap_or_else(|| {
                if is_oauth {
                    "Imported Codex Account".to_string()
                } else {
                    "Imported API Key".to_string()
                }
            });

        // Resolve or create isolated cage profile.
        let profile = if let Some(ref cid) = req.cage_id {
            self.db
                .get_profile(cid)?
                .with_context(|| format!("cage not found: {cid}"))?
        } else if req.create_profile_if_missing.unwrap_or(true) {
            let cc = req.country.unwrap_or_else(|| "US".to_string());
            let (tz, lang) = crate::control_api::region_defaults(&cc);
            let env_cfg = ProfileEnvConfig {
                country: cc,
                lang: lang.to_string(),
                languages: vec![lang.to_string(), "en".to_string()],
                timezone: tz.to_string(),
                ..Default::default()
            };
            profiles_mgr.create_profile(CreateProfileRequest {
                display_name: label.clone(),
                slug: None,
                primary_node_id: req.node_id,
                backup_node_ids: Vec::new(),
                env_config: env_cfg,
                inherit_node_env: None,
                is_caged: Some(req.is_caged.unwrap_or(false)),
            })?
        } else {
            bail!("cage_id is required when create_profile_if_missing is false");
        };

        let binding_id = format!("bind_{}", Uuid::new_v4().simple());
        let secret_id = format!("sec_bind_{}", Uuid::new_v4().simple());
        let now = Database::now_iso();

        let (auth_type, scope, secret_payload) = if is_oauth {
            (
                AuthType::Oauth,
                "codex_oauth",
                VaultSecretPayload::OAuthTokens {
                    access_token,
                    refresh_token,
                    id_token,
                    chatgpt_account_id: acct_id.clone(),
                    email: email.clone(),
                },
            )
        } else {
            (
                AuthType::ApiKey,
                "codex_api_key",
                VaultSecretPayload::ApiKey {
                    api_key: api_key_opt.unwrap_or_default(),
                    organization: None,
                },
            )
        };
        self.db.put_secret(&secret_id, scope, &secret_payload)?;

        let binding = CodexBinding {
            id: binding_id,
            cage_id: profile.id.clone(),
            auth_type,
            account_label: label,
            plan,
            chatgpt_account_id: acct_id,
            email,
            token_expires_at: None,
            last_refresh_at: Some(now.clone()),
            scheduler_state: SchedulerState::Ready,
            cooldown_until: None,
            concurrency_limit: if is_oauth { 2 } else { 4 },
            active_requests: 0,
            fail_streak: 0,
            pool_eligible: req.pool_eligible.unwrap_or(true),
            last_error: None,
            created_at: now.clone(),
            updated_at: now,
        };
        self.db.insert_binding(&binding, &secret_id)?;
        if !profile.codex_home_dir.is_empty() {
            let _ = self.write_auth_json_to_dir(&binding.id, Path::new(&profile.codex_home_dir));
        }
        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: "INFO".to_string(),
            module: "codex_auth".to_string(),
            cage_id: Some(profile.id),
            binding_id: Some(binding.id.clone()),
            message: format!("Imported Cockpit/CLI account {} ({})", binding.account_label, binding.plan),
            created_at: Database::now_iso(),
        });
        Ok(binding)
    }

    /// Import host `~/.codex/auth.json` directly into CAGE CODEX Vault + Cage profile.
    pub fn import_local_cli_auth(
        &self,
        profiles_mgr: &ProfileManager,
        cage_id: Option<String>,
        node_id: Option<String>,
    ) -> Result<CodexBinding> {
        let path = Self::host_codex_home().join("auth.json");
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("read host auth.json at {}", path.display()))?;
        let auth_json: Value = serde_json::from_str(&text)
            .with_context(|| format!("parse JSON in {}", path.display()))?;
        self.import_auth_json(
            ImportAuthJsonRequest {
                cage_id,
                account_label: None,
                plan: None,
                auth_json,
                pool_eligible: Some(true),
                create_profile_if_missing: Some(true),
                country: Some("US".to_string()),
                node_id,
                is_caged: Some(false),
            },
            profiles_mgr,
        )
    }

    /// Query real Codex usage/quota (`wham/usage` or API `/models` headers) strictly through the cage proxy.
    pub async fn check_binding_quota_and_warmup(
        &self,
        binding_id: &str,
        force_refresh: bool,
        perform_warmup_ping: bool,
    ) -> Result<Value> {
        if force_refresh {
            let (b, _) = self
                .db
                .get_binding_with_secret_id(binding_id)?
                .with_context(|| format!("binding not found: {binding_id}"))?;
            if b.auth_type == AuthType::Oauth {
                let _ = self.refresh_oauth_binding(&b.id).await;
            }
        }
        let (binding, secret) = self.get_usable_secret(binding_id).await?;
        let prof = self
            .db
            .get_profile(&binding.cage_id)?
            .context("binding profile missing")?;

        self.nodes
            .ensure_forwarder_for_port(
                prof.local_fwd_port,
                prof.active_node_id.as_deref().or(prof.primary_node_id.as_deref()),
            )
            .await?;

        let client = self.client_for_cage(&prof.id)?;
        let conn_cfg = self
            .db
            .get_connection_settings(&self.cfg)
            .unwrap_or_else(|_| crate::models::ConnectionSettings::from_app_config(&self.cfg));

        let mut snap = QuotaSnapshot {
            binding_id: binding.id.clone(),
            window_5h_used_pct: None,
            window_5h_reset_at: None,
            window_7d_used_pct: None,
            window_7d_reset_at: None,
            rpm_remaining: None,
            tpm_remaining: None,
            rpm_limit: None,
            tpm_limit: None,
            source: "probe_unavailable".to_string(),
            updated_at: Database::now_iso(),
        };
        let status_code: u16;

        match secret {
            VaultSecretPayload::OAuthTokens {
                access_token,
                chatgpt_account_id,
                ..
            } => {
                let base = conn_cfg.codex_backend_base.trim_end_matches('/');
                let usage_url = if base.ends_with("/backend-api/codex") {
                    base.replacen("/backend-api/codex", "/backend-api/wham/usage", 1)
                } else {
                    format!("{base}/wham/usage")
                };
                let mut req = client.get(&usage_url).bearer_auth(&access_token);
                if let Some(ref acct) = chatgpt_account_id {
                    req = req.header("ChatGPT-Account-Id", acct);
                }
                let resp = req.send().await.context("Codex wham/usage probe failed")?;
                status_code = resp.status().as_u16();
                if status_code == 401 || status_code == 403 {
                    let _ = self.db.update_binding_state(
                        &binding.id,
                        SchedulerState::AuthRequired,
                        None,
                        binding.fail_streak + 1,
                        Some(&format!("Quota probe HTTP {status_code}")),
                    );
                } else if resp.status().is_success() {
                    if let Ok(body) = resp.json::<Value>().await {
                        snap.source = "live_wham_usage".to_string();
                        if let Some(p) = body.pointer("/rate_limit/primary_window") {
                            snap.window_5h_used_pct =
                                p.get("used_percent").and_then(|x| x.as_f64());
                            snap.window_5h_reset_at = parse_reset_ts(p.get("reset_at"));
                        }
                        if let Some(s) = body.pointer("/rate_limit/secondary_window") {
                            snap.window_7d_used_pct =
                                s.get("used_percent").and_then(|x| x.as_f64());
                            snap.window_7d_reset_at = parse_reset_ts(s.get("reset_at"));
                        }
                        if let Some(pt) = body.get("plan_type").and_then(|x| x.as_str()) {
                            let norm = match pt.to_ascii_lowercase().as_str() {
                                "pro" => "Pro",
                                "team" => "Team",
                                "business" => "Business",
                                "enterprise" => "Enterprise",
                                "free" => "Free",
                                _ => "Plus",
                            };
                            let _ = self.db.update_binding_plan_identity(&binding.id, None, None, Some(norm));
                        }
                        let _ = self.db.upsert_quota(&snap);
                        let _ = self.db.update_binding_state(&binding.id, SchedulerState::Ready, None, 0, None);
                    }
                }
                if perform_warmup_ping && status_code < 400 {
                    let models_url = format!("{}/models", conn_cfg.openai_api_base.trim_end_matches('/'));
                    let _ = client.get(&models_url).bearer_auth(&access_token).send().await;
                }
            }
            VaultSecretPayload::ApiKey { api_key, organization } => {
                let models_url = format!("{}/models", conn_cfg.openai_api_base.trim_end_matches('/'));
                let mut req = client.get(&models_url).bearer_auth(&api_key);
                if let Some(ref org) = organization {
                    req = req.header("OpenAI-Organization", org);
                }
                let resp = req.send().await.context("API /models warmup probe failed")?;
                status_code = resp.status().as_u16();
                snap.rpm_remaining = resp
                    .headers()
                    .get("x-ratelimit-remaining-requests")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse().ok());
                snap.tpm_remaining = resp
                    .headers()
                    .get("x-ratelimit-remaining-tokens")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse().ok());
                snap.source = "live_api_models".to_string();
                let _ = self.db.upsert_quota(&snap);
            }
            _ => bail!("unsupported binding secret"),
        }

        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: if status_code >= 400 { "WARN" } else { "INFO" }.to_string(),
            module: if perform_warmup_ping { "cockpit_wakeup" } else { "cockpit_quota" }.to_string(),
            cage_id: Some(prof.id),
            binding_id: Some(binding.id.clone()),
            message: format!(
                "{} for {} returned HTTP {} (5h used={:?}%)",
                if perform_warmup_ping { "Wakeup check" } else { "Quota check" },
                binding.account_label,
                status_code,
                snap.window_5h_used_pct
            ),
            created_at: Database::now_iso(),
        });

        Ok(json!({
            "binding_id": binding.id,
            "http_status": status_code,
            "quota": snap,
        }))
    }
}

fn is_token_expiring_soon(token_expires_at: Option<&str>) -> bool {
    match token_expires_at {
        Some(exp_s) => chrono::DateTime::parse_from_rfc3339(exp_s)
            .map(|dt| dt.with_timezone(&Utc) <= Utc::now() + ChronoDuration::seconds(120))
            .unwrap_or(false),
        None => false,
    }
}

fn parse_reset_ts(v: Option<&Value>) -> Option<String> {
    let val = v?;
    if let Some(secs) = val.as_i64() {
        return chrono::DateTime::from_timestamp(secs, 0).map(|dt| dt.to_rfc3339());
    }
    val.as_str().map(|s| s.to_string())
}

fn random_b64_token(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn generate_pkce() -> (String, String) {
    let verifier = random_b64_token(48);
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    (verifier, challenge)
}

fn extract_jwt_identity(jwt: &str) -> (Option<String>, Option<String>, String) {
    let Some(payload_b64) = jwt.split('.').nth(1) else {
        return (None, None, "Plus".to_string());
    };
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(payload_b64) else {
        return (None, None, "Plus".to_string());
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return (None, None, "Plus".to_string());
    };
    let email = v
        .get("email")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    let acct_id = v
        .pointer("/https:~1~1api.openai.com~1auth/chatgpt_account_id")
        .or_else(|| v.get("chatgpt_account_id"))
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    let plan_raw = v
        .pointer("/https:~1~1api.openai.com~1auth/chatgpt_plan_type")
        .or_else(|| v.get("chatgpt_plan_type"))
        .and_then(|x| x.as_str())
        .unwrap_or("plus");
    let plan = match plan_raw.to_ascii_lowercase().as_str() {
        "pro" => "Pro",
        "team" => "Team",
        "business" => "Business",
        "enterprise" => "Enterprise",
        "free" => "Free",
        _ => "Plus",
    }
    .to_string();
    (email, acct_id, plan)
}

fn open_url_in_default_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}
