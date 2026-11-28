use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::config::AppConfig;
use crate::models::{
    AnalyticsBucket, AnalyticsResponse, AppEvent, AuthType, CageProfile, CodexBinding,
    ConnectionSettings, DiagVerdict, GatewayClient, LiveTelemetrySnapshot, NetworkDiagnostic,
    NetworkNode, NodeStatus, ProfileEnvConfig, ProfileRuntimeStatus, ProxyScheme, QuotaSnapshot,
    RequestRecord, SchedulerState, SessionStatus, StoredTheme, UiSettings, VaultSecretPayload,
};
use crate::vault::{EncryptedEnvelope, Vault};

/// Thread-safe repository backed by bundled SQLite (WAL mode) + DPAPI Vault.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    vault: Arc<Vault>,
}

impl Database {
    /// Open or initialize the SQLite database and encrypted Vault.
    pub fn open(db_path: &Path, vault_key_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create db dir {}", parent.display()))?;
        }
        let conn = Connection::open(db_path)
            .with_context(|| format!("open sqlite {}", db_path.display()))?;
        let vault = Vault::open_or_init(vault_key_path)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            vault: Arc::new(vault),
        };
        db.init_schema()?;
        Ok(db)
    }

    /// Create an in-memory database + ephemeral vault for automated tests.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let vault = Vault::ephemeral_for_test();
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            vault: Arc::new(vault),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS vault_secrets (
                id TEXT PRIMARY KEY,
                scope TEXT NOT NULL,
                nonce_b64 TEXT NOT NULL,
                ciphertext_b64 TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS network_nodes (
                id TEXT PRIMARY KEY,
                label TEXT NOT NULL UNIQUE,
                scheme TEXT NOT NULL,
                host TEXT NOT NULL,
                port INTEGER NOT NULL,
                auth_secret_id TEXT,
                country TEXT NOT NULL,
                city TEXT NOT NULL,
                timezone_expected TEXT NOT NULL,
                lang_expected TEXT NOT NULL,
                tier TEXT NOT NULL,
                is_dedicated INTEGER NOT NULL DEFAULT 1,
                status TEXT NOT NULL DEFAULT 'UNKNOWN',
                latency_ms INTEGER,
                exit_ip_observed TEXT,
                last_checked_at TEXT,
                last_error TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS cage_profiles (
                id TEXT PRIMARY KEY,
                slug TEXT NOT NULL UNIQUE,
                display_name TEXT NOT NULL,
                data_dir TEXT NOT NULL,
                cdp_port INTEGER NOT NULL UNIQUE,
                local_fwd_port INTEGER NOT NULL UNIQUE,
                primary_node_id TEXT REFERENCES network_nodes(id) ON DELETE SET NULL,
                active_node_id TEXT REFERENCES network_nodes(id) ON DELETE SET NULL,
                backup_node_ids_json TEXT NOT NULL DEFAULT '[]',
                env_config_json TEXT NOT NULL,
                runtime_status TEXT NOT NULL DEFAULT 'STOPPED',
                browser_pid INTEGER,
                session_status TEXT NOT NULL DEFAULT 'UNKNOWN',
                session_note TEXT,
                session_timer_until TEXT,
                last_diag_id TEXT,
                disk_bytes INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS network_diagnostics (
                id TEXT PRIMARY KEY,
                cage_id TEXT NOT NULL REFERENCES cage_profiles(id) ON DELETE CASCADE,
                node_id TEXT,
                exit_ip TEXT,
                expected_ip TEXT,
                ip_match INTEGER NOT NULL,
                webrtc_candidates_json TEXT NOT NULL,
                webrtc_leak INTEGER NOT NULL,
                dns_leak INTEGER NOT NULL,
                tz_actual TEXT,
                lang_actual TEXT,
                tz_match INTEGER NOT NULL,
                lang_match INTEGER NOT NULL,
                target_reachable INTEGER NOT NULL,
                latency_ms INTEGER,
                verdict TEXT NOT NULL,
                summary TEXT NOT NULL,
                checked_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS codex_bindings (
                id TEXT PRIMARY KEY,
                cage_id TEXT NOT NULL REFERENCES cage_profiles(id) ON DELETE CASCADE,
                auth_type TEXT NOT NULL,
                account_label TEXT NOT NULL,
                chatgpt_account_id TEXT,
                email TEXT,
                secret_id TEXT NOT NULL,
                token_expires_at TEXT,
                last_refresh_at TEXT,
                scheduler_state TEXT NOT NULL DEFAULT 'READY',
                cooldown_until TEXT,
                concurrency_limit INTEGER NOT NULL DEFAULT 2,
                active_requests INTEGER NOT NULL DEFAULT 0,
                fail_streak INTEGER NOT NULL DEFAULT 0,
                pool_eligible INTEGER NOT NULL DEFAULT 0,
                last_error TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS quota_snapshots (
                binding_id TEXT PRIMARY KEY REFERENCES codex_bindings(id) ON DELETE CASCADE,
                window_5h_used_pct REAL,
                window_5h_reset_at TEXT,
                window_7d_used_pct REAL,
                window_7d_reset_at TEXT,
                rpm_remaining INTEGER,
                tpm_remaining INTEGER,
                rpm_limit INTEGER,
                tpm_limit INTEGER,
                source TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS request_records (
                id TEXT PRIMARY KEY,
                trace_id TEXT NOT NULL,
                client_id TEXT,
                binding_id TEXT,
                cage_id TEXT,
                node_id TEXT,
                model TEXT NOT NULL,
                endpoint TEXT NOT NULL,
                stream INTEGER NOT NULL,
                status_code INTEGER NOT NULL,
                prompt_tokens INTEGER,
                completion_tokens INTEGER,
                latency_ttft_ms INTEGER,
                duration_ms INTEGER NOT NULL,
                error_category TEXT,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_req_created ON request_records(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_diag_cage ON network_diagnostics(cage_id, checked_at DESC);

            CREATE TABLE IF NOT EXISTS session_affinity (
                session_key TEXT PRIMARY KEY,
                binding_id TEXT NOT NULL REFERENCES codex_bindings(id) ON DELETE CASCADE,
                expires_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS gateway_clients (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                key_hash TEXT NOT NULL UNIQUE,
                key_prefix TEXT NOT NULL,
                allowed_binding_ids_json TEXT NOT NULL DEFAULT '[]',
                enabled INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                last_used_at TEXT
            );

            CREATE TABLE IF NOT EXISTS app_events (
                id TEXT PRIMARY KEY,
                level TEXT NOT NULL,
                module TEXT NOT NULL,
                cage_id TEXT,
                binding_id TEXT,
                message TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_events_created ON app_events(created_at DESC);

            CREATE TABLE IF NOT EXISTS ui_themes (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                builtin INTEGER NOT NULL DEFAULT 0,
                config_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ui_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                settings_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS connection_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                settings_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS updater_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                settings_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            ",
        )?;

        ensure_column(&conn, "cage_profiles", "codex_home_dir", "TEXT NOT NULL DEFAULT ''")?;
        ensure_column(&conn, "cage_profiles", "device_id", "TEXT NOT NULL DEFAULT ''")?;
        ensure_column(&conn, "cage_profiles", "is_caged", "INTEGER NOT NULL DEFAULT 1")?;
        ensure_column(&conn, "codex_bindings", "plan", "TEXT NOT NULL DEFAULT 'Plus'")?;
        ensure_column(&conn, "request_records", "cached_input_tokens", "INTEGER")?;
        ensure_column(&conn, "request_records", "cost_usd_actual", "REAL")?;
        ensure_column(&conn, "request_records", "cost_usd_estimated", "REAL")?;

        // Reset transient runtime states on clean daemon boot.
        conn.execute(
            "UPDATE cage_profiles SET runtime_status = 'STOPPED', browser_pid = NULL",
            [],
        )?;
        conn.execute("UPDATE codex_bindings SET active_requests = 0", [])?;
        drop(conn);

        self.seed_builtin_themes()?;
        Ok(())
    }

    fn seed_builtin_themes(&self) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        for theme in crate::themes::builtin_themes() {
            let cfg_str = serde_json::to_string(&theme.config)?;
            conn.execute(
                "INSERT INTO ui_themes (id, name, builtin, config_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    config_json = excluded.config_json,
                    updated_at = excluded.updated_at
                 WHERE ui_themes.builtin = 1 AND ui_themes.config_json NOT LIKE '%\"family\"%'",
                params![
                    theme.id,
                    theme.name,
                    theme.builtin as i64,
                    cfg_str,
                    theme.updated_at,
                ],
            )?;
        }
        Ok(())
    }

    pub fn now_iso() -> String {
        Utc::now().to_rfc3339()
    }

    // ---------------- Vault Secret Operations ----------------

    pub fn put_secret(&self, secret_id: &str, scope: &str, payload: &VaultSecretPayload) -> Result<()> {
        let env = self.vault.seal(secret_id, scope, payload)?;
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO vault_secrets (id, scope, nonce_b64, ciphertext_b64, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                scope = excluded.scope,
                nonce_b64 = excluded.nonce_b64,
                ciphertext_b64 = excluded.ciphertext_b64,
                updated_at = excluded.updated_at",
            params![secret_id, env.scope, env.nonce_b64, env.ciphertext_b64, now],
        )?;
        Ok(())
    }

    pub fn get_secret(&self, secret_id: &str) -> Result<Option<VaultSecretPayload>> {
        let row: Option<EncryptedEnvelope> = {
            let conn = self.conn.lock().expect("db lock");
            conn.query_row(
                "SELECT scope, nonce_b64, ciphertext_b64 FROM vault_secrets WHERE id = ?1",
                params![secret_id],
                |r| {
                    Ok(EncryptedEnvelope {
                        scope: r.get(0)?,
                        nonce_b64: r.get(1)?,
                        ciphertext_b64: r.get(2)?,
                    })
                },
            )
            .optional()?
        };
        match row {
            Some(env) => Ok(Some(self.vault.unseal(secret_id, &env)?)),
            None => Ok(None),
        }
    }

    pub fn delete_secret(&self, secret_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("DELETE FROM vault_secrets WHERE id = ?1", params![secret_id])?;
        Ok(())
    }

    // ---------------- Network Nodes ----------------

    pub fn insert_node(&self, node: &NetworkNode, auth_secret_id: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO network_nodes (
                id, label, scheme, host, port, auth_secret_id, country, city,
                timezone_expected, lang_expected, tier, is_dedicated, status,
                latency_ms, exit_ip_observed, last_checked_at, last_error, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![
                node.id,
                node.label,
                node.scheme.as_str(),
                node.host,
                node.port as i64,
                auth_secret_id,
                node.country,
                node.city,
                node.timezone_expected,
                node.lang_expected,
                node.tier,
                node.is_dedicated as i64,
                node.status.as_str(),
                node.latency_ms,
                node.exit_ip_observed,
                node.last_checked_at,
                node.last_error,
                node.created_at,
                node.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_nodes(&self) -> Result<Vec<NetworkNode>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, label, scheme, host, port, auth_secret_id, country, city,
                    timezone_expected, lang_expected, tier, is_dedicated, status,
                    latency_ms, exit_ip_observed, last_checked_at, last_error, created_at, updated_at
             FROM network_nodes ORDER BY label ASC",
        )?;
        let rows = stmt.query_map([], map_node_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_node(&self, id: &str) -> Result<Option<(NetworkNode, Option<String>)>> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT id, label, scheme, host, port, auth_secret_id, country, city,
                    timezone_expected, lang_expected, tier, is_dedicated, status,
                    latency_ms, exit_ip_observed, last_checked_at, last_error, created_at, updated_at
             FROM network_nodes WHERE id = ?1 OR label = ?1",
            params![id],
            |r| {
                let auth_secret_id: Option<String> = r.get(5)?;
                let node = map_node_row(r)?;
                Ok((node, auth_secret_id))
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn update_node_health(
        &self,
        id: &str,
        status: NodeStatus,
        latency_ms: Option<i64>,
        exit_ip_observed: Option<&str>,
        last_error: Option<&str>,
    ) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE network_nodes
             SET status = ?2, latency_ms = ?3, exit_ip_observed = COALESCE(?4, exit_ip_observed),
                 last_checked_at = ?5, last_error = ?6, updated_at = ?5
             WHERE id = ?1",
            params![id, status.as_str(), latency_ms, exit_ip_observed, now, last_error],
        )?;
        Ok(())
    }

    pub fn update_node_geo(
        &self,
        id: &str,
        country: &str,
        city: &str,
        timezone_expected: &str,
        lang_expected: &str,
    ) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE network_nodes
             SET country = ?2, city = ?3, timezone_expected = ?4, lang_expected = ?5, updated_at = ?6
             WHERE id = ?1",
            params![id, country, city, timezone_expected, lang_expected, now],
        )?;
        Ok(())
    }

    pub fn delete_node(&self, id: &str) -> Result<bool> {
        let auth_sec: Option<String> = {
            let conn = self.conn.lock().expect("db lock");
            conn.query_row(
                "SELECT auth_secret_id FROM network_nodes WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?
            .flatten()
        };
        let n = {
            let conn = self.conn.lock().expect("db lock");
            conn.execute("DELETE FROM network_nodes WHERE id = ?1", params![id])?
        };
        if let Some(sec_id) = auth_sec {
            let _ = self.delete_secret(&sec_id);
        }
        Ok(n > 0)
    }

    // ---------------- Cage Profiles ----------------

    pub fn insert_profile(&self, p: &CageProfile) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO cage_profiles (
                id, slug, display_name, data_dir, codex_home_dir, device_id, cdp_port, local_fwd_port,
                primary_node_id, active_node_id, backup_node_ids_json, env_config_json, is_caged,
                runtime_status, browser_pid, session_status, session_note,
                session_timer_until, last_diag_id, disk_bytes, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
            params![
                p.id,
                p.slug,
                p.display_name,
                p.data_dir,
                p.codex_home_dir,
                p.device_id,
                p.cdp_port as i64,
                p.local_fwd_port as i64,
                p.primary_node_id,
                p.active_node_id,
                serde_json::to_string(&p.backup_node_ids)?,
                serde_json::to_string(&p.env_config)?,
                p.is_caged as i64,
                p.runtime_status.as_str(),
                p.browser_pid.map(|v| v as i64),
                p.session_status.as_str(),
                p.session_note,
                p.session_timer_until,
                p.last_diag_id,
                p.disk_bytes as i64,
                p.created_at,
                p.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_profiles(&self) -> Result<Vec<CageProfile>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, slug, display_name, data_dir, cdp_port, local_fwd_port,
                    primary_node_id, active_node_id, backup_node_ids_json, env_config_json,
                    runtime_status, browser_pid, session_status, session_note,
                    session_timer_until, last_diag_id, disk_bytes, created_at, updated_at,
                    codex_home_dir, device_id, is_caged
             FROM cage_profiles ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], map_profile_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_profile(&self, id_or_slug: &str) -> Result<Option<CageProfile>> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT id, slug, display_name, data_dir, cdp_port, local_fwd_port,
                    primary_node_id, active_node_id, backup_node_ids_json, env_config_json,
                    runtime_status, browser_pid, session_status, session_note,
                    session_timer_until, last_diag_id, disk_bytes, created_at, updated_at,
                    codex_home_dir, device_id, is_caged
             FROM cage_profiles WHERE id = ?1 OR slug = ?1",
            params![id_or_slug],
            map_profile_row,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn update_profile_config(
        &self,
        id: &str,
        display_name: &str,
        primary_node_id: Option<&str>,
        backup_node_ids: &[String],
        env_config: &ProfileEnvConfig,
        is_caged: bool,
    ) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE cage_profiles
             SET display_name = ?2, primary_node_id = ?3, active_node_id = ?3,
                 backup_node_ids_json = ?4, env_config_json = ?5, is_caged = ?6, updated_at = ?7
             WHERE id = ?1",
            params![
                id,
                display_name,
                primary_node_id,
                serde_json::to_string(backup_node_ids)?,
                serde_json::to_string(env_config)?,
                is_caged as i64,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn update_profile_runtime(
        &self,
        id: &str,
        status: ProfileRuntimeStatus,
        pid: Option<u32>,
        active_node_id: Option<&str>,
        disk_bytes: Option<u64>,
    ) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE cage_profiles
             SET runtime_status = ?2,
                 browser_pid = ?3,
                 active_node_id = COALESCE(?4, active_node_id),
                 disk_bytes = COALESCE(?5, disk_bytes),
                 updated_at = ?6
             WHERE id = ?1",
            params![
                id,
                status.as_str(),
                pid.map(|v| v as i64),
                active_node_id,
                disk_bytes.map(|v| v as i64),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn update_profile_session(
        &self,
        id: &str,
        session_status: SessionStatus,
        note: Option<&str>,
        timer_until: Option<&str>,
    ) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE cage_profiles
             SET session_status = ?2, session_note = ?3, session_timer_until = ?4, updated_at = ?5
             WHERE id = ?1",
            params![id, session_status.as_str(), note, timer_until, now],
        )?;
        Ok(())
    }

    pub fn set_profile_last_diag(&self, id: &str, diag_id: &str) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE cage_profiles SET last_diag_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, diag_id, now],
        )?;
        Ok(())
    }

    pub fn delete_profile(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("db lock");
        let n = conn.execute("DELETE FROM cage_profiles WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    // ---------------- Network Diagnostics ----------------

    pub fn insert_diagnostic(&self, d: &NetworkDiagnostic) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO network_diagnostics (
                id, cage_id, node_id, exit_ip, expected_ip, ip_match,
                webrtc_candidates_json, webrtc_leak, dns_leak, tz_actual,
                lang_actual, tz_match, lang_match, target_reachable,
                latency_ms, verdict, summary, checked_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                d.id,
                d.cage_id,
                d.node_id,
                d.exit_ip,
                d.expected_ip,
                d.ip_match as i64,
                serde_json::to_string(&d.webrtc_candidates)?,
                d.webrtc_leak as i64,
                d.dns_leak as i64,
                d.tz_actual,
                d.lang_actual,
                d.tz_match as i64,
                d.lang_match as i64,
                d.target_reachable as i64,
                d.latency_ms,
                d.verdict.as_str(),
                d.summary,
                d.checked_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_diagnostics(&self, cage_id: Option<&str>, limit: usize) -> Result<Vec<NetworkDiagnostic>> {
        let conn = self.conn.lock().expect("db lock");
        if let Some(cid) = cage_id {
            let mut stmt = conn.prepare(
                "SELECT id, cage_id, node_id, exit_ip, expected_ip, ip_match,
                        webrtc_candidates_json, webrtc_leak, dns_leak, tz_actual,
                        lang_actual, tz_match, lang_match, target_reachable,
                        latency_ms, verdict, summary, checked_at
                 FROM network_diagnostics WHERE cage_id = ?1 ORDER BY checked_at DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![cid, limit as i64], map_diag_row)?;
            return rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into);
        }
        let mut stmt = conn.prepare(
            "SELECT id, cage_id, node_id, exit_ip, expected_ip, ip_match,
                    webrtc_candidates_json, webrtc_leak, dns_leak, tz_actual,
                    lang_actual, tz_match, lang_match, target_reachable,
                    latency_ms, verdict, summary, checked_at
             FROM network_diagnostics ORDER BY checked_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], map_diag_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    // ---------------- Codex Bindings & Quotas ----------------

    pub fn insert_binding(&self, b: &CodexBinding, secret_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO codex_bindings (
                id, cage_id, auth_type, account_label, chatgpt_account_id, email,
                secret_id, token_expires_at, last_refresh_at, scheduler_state,
                cooldown_until, concurrency_limit, active_requests, fail_streak,
                pool_eligible, last_error, created_at, updated_at, plan
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![
                b.id,
                b.cage_id,
                b.auth_type.as_str(),
                b.account_label,
                b.chatgpt_account_id,
                b.email,
                secret_id,
                b.token_expires_at,
                b.last_refresh_at,
                b.scheduler_state.as_str(),
                b.cooldown_until,
                b.concurrency_limit as i64,
                b.active_requests as i64,
                b.fail_streak as i64,
                b.pool_eligible as i64,
                b.last_error,
                b.created_at,
                b.updated_at,
                b.plan,
            ],
        )?;
        Ok(())
    }

    pub fn list_bindings(&self) -> Result<Vec<CodexBinding>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, cage_id, auth_type, account_label, chatgpt_account_id, email,
                    secret_id, token_expires_at, last_refresh_at, scheduler_state,
                    cooldown_until, concurrency_limit, active_requests, fail_streak,
                    pool_eligible, last_error, created_at, updated_at, plan
             FROM codex_bindings ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], map_binding_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_binding_with_secret_id(&self, id: &str) -> Result<Option<(CodexBinding, String)>> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT id, cage_id, auth_type, account_label, chatgpt_account_id, email,
                    secret_id, token_expires_at, last_refresh_at, scheduler_state,
                    cooldown_until, concurrency_limit, active_requests, fail_streak,
                    pool_eligible, last_error, created_at, updated_at, plan
             FROM codex_bindings WHERE id = ?1",
            params![id],
            |r| {
                let sec: String = r.get(6)?;
                let b = map_binding_row(r)?;
                Ok((b, sec))
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn update_binding_state(
        &self,
        id: &str,
        state: SchedulerState,
        cooldown_until: Option<&str>,
        fail_streak: u32,
        last_error: Option<&str>,
    ) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE codex_bindings
             SET scheduler_state = ?2, cooldown_until = ?3, fail_streak = ?4,
                 last_error = ?5, updated_at = ?6
             WHERE id = ?1",
            params![id, state.as_str(), cooldown_until, fail_streak as i64, last_error, now],
        )?;
        Ok(())
    }

    pub fn update_binding_token_meta(
        &self,
        id: &str,
        token_expires_at: Option<&str>,
        last_refresh_at: Option<&str>,
    ) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE codex_bindings
             SET token_expires_at = ?2, last_refresh_at = ?3, updated_at = ?4
             WHERE id = ?1",
            params![id, token_expires_at, last_refresh_at, now],
        )?;
        Ok(())
    }

    pub fn set_binding_active_requests(&self, id: &str, active: u32) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE codex_bindings SET active_requests = ?2 WHERE id = ?1",
            params![id, active as i64],
        )?;
        Ok(())
    }

    pub fn update_binding_config(
        &self,
        id: &str,
        account_label: Option<&str>,
        plan: Option<&str>,
        concurrency_limit: Option<u32>,
        pool_eligible: Option<bool>,
        scheduler_state: Option<SchedulerState>,
        reset_cooldown: bool,
    ) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE codex_bindings
             SET account_label = COALESCE(?2, account_label),
                 plan = COALESCE(?3, plan),
                 concurrency_limit = COALESCE(?4, concurrency_limit),
                 pool_eligible = COALESCE(?5, pool_eligible),
                 scheduler_state = CASE
                    WHEN ?6 IS NOT NULL THEN ?6
                    WHEN ?7 = 1 THEN 'READY'
                    ELSE scheduler_state
                 END,
                 cooldown_until = CASE WHEN ?7 = 1 THEN NULL ELSE cooldown_until END,
                 fail_streak = CASE WHEN ?7 = 1 THEN 0 ELSE fail_streak END,
                 last_error = CASE WHEN ?7 = 1 THEN NULL ELSE last_error END,
                 updated_at = ?8
             WHERE id = ?1",
            params![
                id,
                account_label,
                plan,
                concurrency_limit.map(|v| v.max(1) as i64),
                pool_eligible.map(|v| v as i64),
                scheduler_state.map(|s| s.as_str().to_string()),
                reset_cooldown as i64,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn update_binding_plan_identity(
        &self,
        id: &str,
        email: Option<&str>,
        chatgpt_account_id: Option<&str>,
        plan: Option<&str>,
    ) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE codex_bindings
             SET email = COALESCE(?2, email),
                 chatgpt_account_id = COALESCE(?3, chatgpt_account_id),
                 plan = COALESCE(?4, plan),
                 updated_at = ?5
             WHERE id = ?1",
            params![id, email, chatgpt_account_id, plan, now],
        )?;
        Ok(())
    }

    pub fn delete_binding(&self, id: &str) -> Result<bool> {
        let sec: Option<String> = {
            let conn = self.conn.lock().expect("db lock");
            conn.query_row(
                "SELECT secret_id FROM codex_bindings WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?
        };
        let n = {
            let conn = self.conn.lock().expect("db lock");
            conn.execute("DELETE FROM codex_bindings WHERE id = ?1", params![id])?
        };
        if let Some(sec_id) = sec {
            let _ = self.delete_secret(&sec_id);
        }
        Ok(n > 0)
    }

    pub fn upsert_quota(&self, q: &QuotaSnapshot) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO quota_snapshots (
                binding_id, window_5h_used_pct, window_5h_reset_at, window_7d_used_pct,
                window_7d_reset_at, rpm_remaining, tpm_remaining, rpm_limit, tpm_limit,
                source, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            ON CONFLICT(binding_id) DO UPDATE SET
                window_5h_used_pct = COALESCE(excluded.window_5h_used_pct, quota_snapshots.window_5h_used_pct),
                window_5h_reset_at = COALESCE(excluded.window_5h_reset_at, quota_snapshots.window_5h_reset_at),
                window_7d_used_pct = COALESCE(excluded.window_7d_used_pct, quota_snapshots.window_7d_used_pct),
                window_7d_reset_at = COALESCE(excluded.window_7d_reset_at, quota_snapshots.window_7d_reset_at),
                rpm_remaining = COALESCE(excluded.rpm_remaining, quota_snapshots.rpm_remaining),
                tpm_remaining = COALESCE(excluded.tpm_remaining, quota_snapshots.tpm_remaining),
                rpm_limit = COALESCE(excluded.rpm_limit, quota_snapshots.rpm_limit),
                tpm_limit = COALESCE(excluded.tpm_limit, quota_snapshots.tpm_limit),
                source = excluded.source,
                updated_at = excluded.updated_at",
            params![
                q.binding_id,
                q.window_5h_used_pct,
                q.window_5h_reset_at,
                q.window_7d_used_pct,
                q.window_7d_reset_at,
                q.rpm_remaining,
                q.tpm_remaining,
                q.rpm_limit,
                q.tpm_limit,
                q.source,
                q.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_quotas(&self) -> Result<Vec<QuotaSnapshot>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT binding_id, window_5h_used_pct, window_5h_reset_at, window_7d_used_pct,
                    window_7d_reset_at, rpm_remaining, tpm_remaining, rpm_limit, tpm_limit,
                    source, updated_at
             FROM quota_snapshots",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(QuotaSnapshot {
                binding_id: r.get(0)?,
                window_5h_used_pct: r.get(1)?,
                window_5h_reset_at: r.get(2)?,
                window_7d_used_pct: r.get(3)?,
                window_7d_reset_at: r.get(4)?,
                rpm_remaining: r.get(5)?,
                tpm_remaining: r.get(6)?,
                rpm_limit: r.get(7)?,
                tpm_limit: r.get(8)?,
                source: r.get(9)?,
                updated_at: r.get(10)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    // ---------------- Session Affinity ----------------

    pub fn get_session_affinity(&self, session_key: &str) -> Result<Option<String>> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT binding_id, expires_at FROM session_affinity WHERE session_key = ?1",
                params![session_key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match row {
            Some((bid, exp)) if exp > now => Ok(Some(bid)),
            Some(_) => {
                conn.execute("DELETE FROM session_affinity WHERE session_key = ?1", params![session_key])?;
                Ok(None)
            }
            None => Ok(None),
        }
    }

    pub fn set_session_affinity(&self, session_key: &str, binding_id: &str, expires_at: &str) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO session_affinity (session_key, binding_id, expires_at, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(session_key) DO UPDATE SET
                binding_id = excluded.binding_id,
                expires_at = excluded.expires_at,
                updated_at = excluded.updated_at",
            params![session_key, binding_id, expires_at, now],
        )?;
        Ok(())
    }

    // ---------------- Gateway Clients & History & Events ----------------

    pub fn insert_gateway_client(&self, c: &GatewayClient, key_hash: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO gateway_clients (id, name, key_hash, key_prefix, allowed_binding_ids_json, enabled, created_at, last_used_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                c.id,
                c.name,
                key_hash,
                c.key_prefix,
                serde_json::to_string(&c.allowed_binding_ids)?,
                c.enabled as i64,
                c.created_at,
                c.last_used_at,
            ],
        )?;
        Ok(())
    }

    pub fn find_gateway_client_by_hash(&self, key_hash: &str) -> Result<Option<GatewayClient>> {
        let conn = self.conn.lock().expect("db lock");
        let client: Option<GatewayClient> = conn
            .query_row(
                "SELECT id, name, key_prefix, allowed_binding_ids_json, enabled, created_at, last_used_at
                 FROM gateway_clients WHERE key_hash = ?1",
                params![key_hash],
                |r| {
                    let allowed_json: String = r.get(3)?;
                    Ok(GatewayClient {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        key_prefix: r.get(2)?,
                        allowed_binding_ids: serde_json::from_str(&allowed_json).unwrap_or_default(),
                        enabled: r.get::<_, i64>(4)? != 0,
                        created_at: r.get(5)?,
                        last_used_at: r.get(6)?,
                    })
                },
            )
            .optional()?;
        if let Some(ref c) = client {
            let _ = conn.execute(
                "UPDATE gateway_clients SET last_used_at = ?2 WHERE id = ?1",
                params![c.id, Self::now_iso()],
            );
        }
        Ok(client)
    }

    pub fn list_gateway_clients(&self) -> Result<Vec<GatewayClient>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, name, key_prefix, allowed_binding_ids_json, enabled, created_at, last_used_at
             FROM gateway_clients ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let allowed_json: String = r.get(3)?;
            Ok(GatewayClient {
                id: r.get(0)?,
                name: r.get(1)?,
                key_prefix: r.get(2)?,
                allowed_binding_ids: serde_json::from_str(&allowed_json).unwrap_or_default(),
                enabled: r.get::<_, i64>(4)? != 0,
                created_at: r.get(5)?,
                last_used_at: r.get(6)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn insert_request(&self, r: &RequestRecord) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO request_records (
                id, trace_id, client_id, binding_id, cage_id, node_id, model,
                endpoint, stream, status_code, prompt_tokens, completion_tokens,
                cached_input_tokens, cost_usd_actual, cost_usd_estimated,
                latency_ttft_ms, duration_ms, error_category, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![
                r.id,
                r.trace_id,
                r.client_id,
                r.binding_id,
                r.cage_id,
                r.node_id,
                r.model,
                r.endpoint,
                r.stream as i64,
                r.status_code as i64,
                r.prompt_tokens,
                r.completion_tokens,
                r.cached_input_tokens,
                r.cost_usd_actual,
                r.cost_usd_estimated,
                r.latency_ttft_ms,
                r.duration_ms,
                r.error_category,
                r.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_requests(&self, limit: usize) -> Result<Vec<RequestRecord>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, trace_id, client_id, binding_id, cage_id, node_id, model,
                    endpoint, stream, status_code, prompt_tokens, completion_tokens,
                    cached_input_tokens, cost_usd_actual, cost_usd_estimated,
                    latency_ttft_ms, duration_ms, error_category, created_at
             FROM request_records ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(RequestRecord {
                id: r.get(0)?,
                trace_id: r.get(1)?,
                client_id: r.get(2)?,
                binding_id: r.get(3)?,
                cage_id: r.get(4)?,
                node_id: r.get(5)?,
                model: r.get(6)?,
                endpoint: r.get(7)?,
                stream: r.get::<_, i64>(8)? != 0,
                status_code: r.get::<_, i64>(9)? as u16,
                prompt_tokens: r.get(10)?,
                completion_tokens: r.get(11)?,
                cached_input_tokens: r.get(12)?,
                cost_usd_actual: r.get(13)?,
                cost_usd_estimated: r.get(14)?,
                latency_ttft_ms: r.get(15)?,
                duration_ms: r.get(16)?,
                error_category: r.get(17)?,
                created_at: r.get(18)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Compute real bucketed analytics for Spend | Requests | Tokens without double-counting
    /// cached input tokens into uncached input tokens.
    pub fn query_analytics(
        &self,
        range: &str,
        custom_from: Option<&str>,
        custom_to: Option<&str>,
    ) -> Result<AnalyticsResponse> {
        let now = Utc::now();
        let (start_dt, end_dt, bucket_count, fmt_str) = match range {
            "1h" => (now - chrono::Duration::hours(1), now, 12usize, "%H:%M"),
            "24h" => (now - chrono::Duration::hours(24), now, 24usize, "%H:00"),
            "7d" => (now - chrono::Duration::days(7), now, 7usize, "%a"),
            "30d" => (now - chrono::Duration::days(30), now, 30usize, "%m-%d"),
            "custom" => {
                let s = custom_from
                    .and_then(|x| chrono::DateTime::parse_from_rfc3339(x).ok())
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or(now - chrono::Duration::hours(24));
                let e = custom_to
                    .and_then(|x| chrono::DateTime::parse_from_rfc3339(x).ok())
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or(now);
                (s, e.max(s + chrono::Duration::minutes(1)), 16usize, "%m-%d %H:%M")
            }
            _ => (now - chrono::Duration::days(90), now, 18usize, "%m-%d"),
        };

        let span = (end_dt - start_dt).num_seconds().max(60);
        let prev_start = start_dt - chrono::Duration::seconds(span);
        let records = self.list_requests(5000)?;

        let mut buckets: Vec<AnalyticsBucket> = (0..bucket_count)
            .map(|i| {
                let b_ts = start_dt + chrono::Duration::seconds((span * i as i64) / bucket_count as i64);
                AnalyticsBucket {
                    ts: b_ts.to_rfc3339(),
                    label: b_ts.format(fmt_str).to_string(),
                    spend_actual_usd: 0.0,
                    spend_estimated_usd: 0.0,
                    requests_total: 0,
                    requests_success: 0,
                    requests_failed: 0,
                    input_tokens: 0,
                    output_tokens: 0,
                    cached_input_tokens: 0,
                }
            })
            .collect();

        let mut total_actual = 0.0f64;
        let mut total_est = 0.0f64;
        let mut prev_spend = 0.0f64;
        let mut total_req = 0u64;
        let mut ok_req = 0u64;
        let mut fail_req = 0u64;
        let mut prev_req = 0u64;
        let mut total_in = 0i64;
        let mut total_out = 0i64;
        let mut total_cached = 0i64;

        for r in records {
            let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&r.created_at) else {
                continue;
            };
            let dt = dt.with_timezone(&Utc);
            let act = r.cost_usd_actual.unwrap_or(0.0);
            let est = r.cost_usd_estimated.unwrap_or(0.0);

            if dt >= prev_start && dt < start_dt {
                prev_spend += act + est;
                prev_req += 1;
                continue;
            }
            if dt < start_dt || dt > end_dt {
                continue;
            }

            let offset = (dt - start_dt).num_seconds().clamp(0, span - 1);
            let idx = ((offset as usize) * bucket_count / (span as usize)).min(bucket_count - 1);
            let b = &mut buckets[idx];

            let cached = r.cached_input_tokens.unwrap_or(0).max(0);
            let raw_in = r.prompt_tokens.unwrap_or(0).max(0);
            let uncached_in = (raw_in - cached).max(0);
            let out = r.completion_tokens.unwrap_or(0).max(0);

            b.spend_actual_usd += act;
            b.spend_estimated_usd += est;
            b.requests_total += 1;
            if (200..400).contains(&r.status_code) {
                b.requests_success += 1;
                ok_req += 1;
            } else {
                b.requests_failed += 1;
                fail_req += 1;
            }
            b.input_tokens += uncached_in;
            b.output_tokens += out;
            b.cached_input_tokens += cached;

            total_actual += act;
            total_est += est;
            total_req += 1;
            total_in += uncached_in;
            total_out += out;
            total_cached += cached;
        }

        let cur_spend = total_actual + total_est;
        let spend_delta_pct = if prev_spend > 0.0 {
            Some(((cur_spend - prev_spend) / prev_spend) * 100.0)
        } else {
            None
        };
        let requests_delta_pct = if prev_req > 0 {
            Some(((total_req as f64 - prev_req as f64) / prev_req as f64) * 100.0)
        } else {
            None
        };

        Ok(AnalyticsResponse {
            range: range.to_string(),
            total_spend_actual_usd: total_actual,
            total_spend_estimated_usd: total_est,
            spend_delta_pct,
            total_requests: total_req,
            success_requests: ok_req,
            failed_requests: fail_req,
            requests_delta_pct,
            total_input_tokens: total_in,
            total_output_tokens: total_out,
            total_cached_input_tokens: total_cached,
            buckets,
        })
    }

    /// Compute real sliding-window Live Telemetry throughput (tokens/sec).
    pub fn live_telemetry(&self, window_secs: u64) -> Result<LiveTelemetrySnapshot> {
        let now = Utc::now();
        let cutoff = now - chrono::Duration::seconds(window_secs.max(1) as i64);
        let mut in_sum = 0i64;
        let mut out_sum = 0i64;
        let mut cached_sum = 0i64;

        for r in self.list_requests(400)? {
            let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&r.created_at) else {
                continue;
            };
            if dt.with_timezone(&Utc) < cutoff {
                break;
            }
            let cached = r.cached_input_tokens.unwrap_or(0).max(0);
            let uncached = (r.prompt_tokens.unwrap_or(0).max(0) - cached).max(0);
            in_sum += uncached;
            out_sum += r.completion_tokens.unwrap_or(0).max(0);
            cached_sum += cached;
        }

        let active_requests: u32 = self
            .list_bindings()?
            .into_iter()
            .map(|b| b.active_requests)
            .sum();
        let w = window_secs.max(1) as f64;
        Ok(LiveTelemetrySnapshot {
            active_requests,
            in_tokens_per_sec: in_sum as f64 / w,
            out_tokens_per_sec: out_sum as f64 / w,
            cached_tokens_per_sec: cached_sum as f64 / w,
            window_seconds: window_secs.max(1),
            updated_at: now.to_rfc3339(),
        })
    }

    // ---------------- UI Themes & Settings ----------------

    pub fn list_themes(&self) -> Result<Vec<StoredTheme>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, name, builtin, config_json, updated_at FROM ui_themes ORDER BY builtin DESC, name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let cfg_s: String = r.get(3)?;
            Ok(StoredTheme {
                id: r.get(0)?,
                name: r.get(1)?,
                builtin: r.get::<_, i64>(2)? != 0,
                config: serde_json::from_str(&cfg_s).unwrap_or_default(),
                updated_at: r.get(4)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_theme(&self, id: &str) -> Result<Option<StoredTheme>> {
        let conn = self.conn.lock().expect("db lock");
        conn.query_row(
            "SELECT id, name, builtin, config_json, updated_at FROM ui_themes WHERE id = ?1",
            params![id],
            |r| {
                let cfg_s: String = r.get(3)?;
                Ok(StoredTheme {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    builtin: r.get::<_, i64>(2)? != 0,
                    config: serde_json::from_str(&cfg_s).unwrap_or_default(),
                    updated_at: r.get(4)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn upsert_theme(&self, theme: &StoredTheme) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO ui_themes (id, name, builtin, config_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                config_json = excluded.config_json,
                updated_at = excluded.updated_at",
            params![
                theme.id,
                theme.name,
                theme.builtin as i64,
                serde_json::to_string(&theme.config)?,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn delete_custom_theme(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("db lock");
        let n = conn.execute(
            "DELETE FROM ui_themes WHERE id = ?1 AND builtin = 0",
            params![id],
        )?;
        Ok(n > 0)
    }

    pub fn get_ui_settings(&self) -> Result<UiSettings> {
        let conn = self.conn.lock().expect("db lock");
        let raw: Option<String> = conn
            .query_row(
                "SELECT settings_json FROM ui_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(s) = raw {
            if let Ok(parsed) = serde_json::from_str::<UiSettings>(&s) {
                return Ok(parsed);
            }
        }
        let mut def = UiSettings::default();
        def.updated_at = Self::now_iso();
        Ok(def)
    }

    pub fn save_ui_settings(&self, mut settings: UiSettings) -> Result<UiSettings> {
        settings.updated_at = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO ui_settings (id, settings_json, updated_at)
             VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET
                settings_json = excluded.settings_json,
                updated_at = excluded.updated_at",
            params![serde_json::to_string(&settings)?, settings.updated_at],
        )?;
        Ok(settings)
    }

    pub fn get_connection_settings(&self, cfg: &AppConfig) -> Result<ConnectionSettings> {
        let conn = self.conn.lock().expect("db lock");
        let raw: Option<String> = conn
            .query_row(
                "SELECT settings_json FROM connection_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(s) = raw {
            if let Ok(parsed) = serde_json::from_str::<ConnectionSettings>(&s) {
                return Ok(parsed);
            }
        }
        let mut def = ConnectionSettings::from_app_config(cfg);
        def.updated_at = Self::now_iso();
        Ok(def)
    }

    pub fn save_connection_settings(&self, mut settings: ConnectionSettings) -> Result<ConnectionSettings> {
        settings.updated_at = Self::now_iso();
        settings.max_queue_depth = settings.max_queue_depth.clamp(4, 2048);
        settings.queue_wait_timeout_ms = settings.queue_wait_timeout_ms.clamp(1000, 300_000);
        settings.connect_timeout_secs = settings.connect_timeout_secs.clamp(2, 120);
        settings.request_timeout_secs = settings.request_timeout_secs.clamp(5, 600);
        settings.auto_refresh_minutes = settings.auto_refresh_minutes.clamp(1, 240);
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO connection_settings (id, settings_json, updated_at)
             VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET
                settings_json = excluded.settings_json,
                updated_at = excluded.updated_at",
            params![serde_json::to_string(&settings)?, settings.updated_at],
        )?;
        Ok(settings)
    }

    pub fn insert_event(&self, ev: &AppEvent) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO app_events (id, level, module, cage_id, binding_id, message, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![ev.id, ev.level, ev.module, ev.cage_id, ev.binding_id, ev.message, ev.created_at],
        )?;
        Ok(())
    }

    pub fn list_events(&self, limit: usize) -> Result<Vec<AppEvent>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, level, module, cage_id, binding_id, message, created_at
             FROM app_events ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(AppEvent {
                id: r.get(0)?,
                level: r.get(1)?,
                module: r.get(2)?,
                cage_id: r.get(3)?,
                binding_id: r.get(4)?,
                message: r.get(5)?,
                created_at: r.get(6)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    // ---------------- Updater Settings ----------------

    pub fn get_updater_settings_json(&self) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT settings_json FROM updater_settings WHERE id = 1")?;
        let mut rows = stmt.query([])?;
        if let Some(r) = rows.next()? {
            Ok(Some(r.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn save_updater_settings_json(&self, settings_json: &str) -> Result<()> {
        let now = Self::now_iso();
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO updater_settings (id, settings_json, updated_at)
             VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET settings_json = excluded.settings_json, updated_at = excluded.updated_at",
            params![settings_json, now],
        )?;
        Ok(())
    }
}

fn map_node_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<NetworkNode> {
    let scheme_s: String = r.get(2)?;
    let auth_sec: Option<String> = r.get(5)?;
    let status_s: String = r.get(12)?;
    Ok(NetworkNode {
        id: r.get(0)?,
        label: r.get(1)?,
        scheme: ProxyScheme::parse(&scheme_s).unwrap_or(ProxyScheme::Http),
        host: r.get(3)?,
        port: r.get::<_, i64>(4)? as u16,
        has_auth: auth_sec.is_some(),
        country: r.get(6)?,
        city: r.get(7)?,
        timezone_expected: r.get(8)?,
        lang_expected: r.get(9)?,
        tier: r.get(10)?,
        is_dedicated: r.get::<_, i64>(11)? != 0,
        status: NodeStatus::parse(&status_s),
        latency_ms: r.get(13)?,
        exit_ip_observed: r.get(14)?,
        last_checked_at: r.get(15)?,
        last_error: r.get(16)?,
        created_at: r.get(17)?,
        updated_at: r.get(18)?,
    })
}

fn ensure_column(conn: &Connection, table: &str, column: &str, definition: &str) -> Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let existing: Vec<String> = stmt
        .query_map([], |r| r.get(1))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if !existing.iter().any(|c| c == column) {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
            [],
        )?;
    }
    Ok(())
}

fn map_profile_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CageProfile> {
    let backup_json: String = r.get(8)?;
    let env_json: String = r.get(9)?;
    let rt_s: String = r.get(10)?;
    let pid_opt: Option<i64> = r.get(11)?;
    let sess_s: String = r.get(12)?;
    Ok(CageProfile {
        id: r.get(0)?,
        slug: r.get(1)?,
        display_name: r.get(2)?,
        data_dir: r.get(3)?,
        codex_home_dir: r.get::<_, String>(19).unwrap_or_default(),
        device_id: r.get::<_, String>(20).unwrap_or_default(),
        cdp_port: r.get::<_, i64>(4)? as u16,
        local_fwd_port: r.get::<_, i64>(5)? as u16,
        primary_node_id: r.get(6)?,
        active_node_id: r.get(7)?,
        backup_node_ids: serde_json::from_str(&backup_json).unwrap_or_default(),
        env_config: serde_json::from_str(&env_json).unwrap_or_default(),
        is_caged: r.get::<_, i64>(21).unwrap_or(1) != 0,
        runtime_status: ProfileRuntimeStatus::parse(&rt_s),
        browser_pid: pid_opt.map(|v| v as u32),
        session_status: SessionStatus::parse(&sess_s),
        session_note: r.get(13)?,
        session_timer_until: r.get(14)?,
        last_diag_id: r.get(15)?,
        disk_bytes: r.get::<_, i64>(16)? as u64,
        created_at: r.get(17)?,
        updated_at: r.get(18)?,
    })
}

fn map_diag_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<NetworkDiagnostic> {
    let cand_json: String = r.get(6)?;
    let verdict_s: String = r.get(15)?;
    Ok(NetworkDiagnostic {
        id: r.get(0)?,
        cage_id: r.get(1)?,
        node_id: r.get(2)?,
        exit_ip: r.get(3)?,
        expected_ip: r.get(4)?,
        ip_match: r.get::<_, i64>(5)? != 0,
        webrtc_candidates: serde_json::from_str(&cand_json).unwrap_or_default(),
        webrtc_leak: r.get::<_, i64>(7)? != 0,
        dns_leak: r.get::<_, i64>(8)? != 0,
        tz_actual: r.get(9)?,
        lang_actual: r.get(10)?,
        tz_match: r.get::<_, i64>(11)? != 0,
        lang_match: r.get::<_, i64>(12)? != 0,
        target_reachable: r.get::<_, i64>(13)? != 0,
        latency_ms: r.get(14)?,
        verdict: DiagVerdict::parse(&verdict_s),
        summary: r.get(16)?,
        checked_at: r.get(17)?,
    })
}

fn map_binding_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CodexBinding> {
    let auth_s: String = r.get(2)?;
    let state_s: String = r.get(9)?;
    Ok(CodexBinding {
        id: r.get(0)?,
        cage_id: r.get(1)?,
        auth_type: AuthType::parse(&auth_s).unwrap_or(AuthType::Oauth),
        account_label: r.get(3)?,
        plan: r.get::<_, String>(18).unwrap_or_else(|_| "Plus".to_string()),
        chatgpt_account_id: r.get(4)?,
        email: r.get(5)?,
        token_expires_at: r.get(7)?,
        last_refresh_at: r.get(8)?,
        scheduler_state: SchedulerState::parse(&state_s),
        cooldown_until: r.get(10)?,
        concurrency_limit: r.get::<_, i64>(11)? as u32,
        active_requests: r.get::<_, i64>(12)? as u32,
        fail_streak: r.get::<_, i64>(13)? as u32,
        pool_eligible: r.get::<_, i64>(14)? != 0,
        last_error: r.get(15)?,
        created_at: r.get(16)?,
        updated_at: r.get(17)?,
    })
}
