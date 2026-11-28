pub mod cdp;
pub mod codex_auth;
pub mod config;
pub mod control_api;
pub mod db;
pub mod diagnostics;
pub mod gateway;
pub mod models;
pub mod node_manager;
pub mod profile_manager;
pub mod proxy_fwd;
pub mod redact;
pub mod scheduler;
pub mod session_manager;
pub mod themes;
pub mod updater;
pub mod vault;

use anyhow::Result;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;

use crate::codex_auth::CodexAuthManager;
use crate::config::AppConfig;
use crate::db::Database;
use crate::diagnostics::DiagnosticsEngine;
use crate::gateway::ApiGateway;
use crate::models::{AppEvent, ProfileRuntimeStatus};
use crate::node_manager::NodeManager;
use crate::profile_manager::ProfileManager;
use crate::scheduler::ResourceScheduler;
use crate::session_manager::SessionManager;
use crate::updater::UpdaterManager;

/// Top-level standalone engine combining all 8 CAGE CODEX subsystems.
#[derive(Clone)]
pub struct CageEngine {
    pub cfg: AppConfig,
    pub db: Database,
    pub nodes: NodeManager,
    pub profiles: ProfileManager,
    pub sessions: SessionManager,
    pub diagnostics: DiagnosticsEngine,
    pub auth: CodexAuthManager,
    pub scheduler: ResourceScheduler,
    pub gateway: ApiGateway,
    pub updater: UpdaterManager,
    pub event_tx: broadcast::Sender<AppEvent>,
    exit_handler: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
}

impl CageEngine {
    /// Initialize persistent engine using DPAPI Vault & bundled SQLite at `cfg.data_dir`.
    pub fn open(cfg: AppConfig) -> Result<Self> {
        let db = Database::open(&cfg.db_path(), &cfg.vault_key_path())?;
        Self::from_database(cfg, db)
    }

    /// Initialize in-memory engine (useful for isolated integration tests).
    pub fn open_in_memory(cfg: AppConfig) -> Result<Self> {
        let db = Database::open_in_memory()?;
        Self::from_database(cfg, db)
    }

    fn from_database(cfg: AppConfig, db: Database) -> Result<Self> {
        let nodes = NodeManager::new(db.clone(), cfg.clone());
        let profiles = ProfileManager::new(db.clone(), cfg.clone(), nodes.clone());
        let sessions = SessionManager::new(db.clone(), profiles.clone());
        let diagnostics = DiagnosticsEngine::new(db.clone(), cfg.clone(), profiles.clone());
        let auth = CodexAuthManager::new(db.clone(), cfg.clone(), profiles.clone(), nodes.clone());
        let scheduler = ResourceScheduler::new(db.clone(), cfg.clone());
        let gateway = ApiGateway::new(
            db.clone(),
            cfg.clone(),
            nodes.clone(),
            auth.clone(),
            scheduler.clone(),
        );
        gateway.ensure_default_client_key()?;
        let updater = UpdaterManager::new(db.clone());
        let (event_tx, _) = broadcast::channel(256);

        Ok(Self {
            cfg,
            db,
            nodes,
            profiles,
            sessions,
            diagnostics,
            auth,
            scheduler,
            gateway,
            updater,
            event_tx,
            exit_handler: Arc::new(Mutex::new(None)),
        })
    }

    pub fn set_exit_handler(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.exit_handler.lock() {
            *guard = Some(cb);
        }
    }

    pub fn exit_callback(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        self.exit_handler.lock().ok().and_then(|g| g.clone())
    }

    /// Spawn background maintenance loops: cooldown recovery, session timers, and periodic node probes.
    pub fn spawn_background_loops(&self) {
        let sched = self.scheduler.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let _ = sched.reconcile_cooldowns().await;
            }
        });

        let sess = self.sessions.clone();
        let tx = self.event_tx.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(15)).await;
                if let Ok(events) = sess.process_due_timers() {
                    for ev in events {
                        let _ = tx.send(ev);
                    }
                }
            }
        });

        let nodes = self.nodes.clone();
        let interval = self.cfg.node_probe_interval_secs.max(15);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(interval)).await;
                let _ = nodes.probe_all().await;
            }
        });

        let profs = self.profiles.clone();
        let prof_tx = self.event_tx.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(4)).await;
                if profs.reconcile_exited_browsers().await {
                    let _ = prof_tx.send(AppEvent {
                        id: format!("ev_{}", uuid::Uuid::new_v4().simple()),
                        level: "INFO".to_string(),
                        module: "profile_manager".to_string(),
                        cage_id: None,
                        binding_id: None,
                        message: "Browser exit detected; runtime status reconciled".to_string(),
                        created_at: crate::db::Database::now_iso(),
                    });
                }
            }
        });
    }

    /// Gracefully close all running browser cages (preserving cookies/history/logins)
    /// and stop all local proxy forwarders.
    pub async fn shutdown_all(&self) {
        if let Ok(profs) = self.profiles.list_profiles() {
            for p in profs {
                if p.runtime_status == ProfileRuntimeStatus::Running {
                    let _ = self.profiles.stop_profile(&p.id).await;
                }
                self.nodes.stop_forwarder(p.local_fwd_port).await;
            }
        }
    }
}
