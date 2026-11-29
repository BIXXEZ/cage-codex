use anyhow::{Result, bail};
use chrono::{Duration as ChronoDuration, Utc};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify};
use uuid::Uuid;

use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{
    AppEvent, AuthType, CodexBinding, ConnectionSettings, NodeStatus, QuotaSnapshot,
    SchedulerState,
};

/// Constraints passed to the Resource Scheduler when requesting an execution slot.
#[derive(Debug, Clone, Default)]
pub struct AcquireRequest {
    pub pinned_binding_id: Option<String>,
    pub pinned_cage_id: Option<String>,
    pub session_key: Option<String>,
    pub allowed_binding_ids: Vec<String>,
    pub exclude_binding_ids: Vec<String>,
}

/// Snapshot of scheduler queue and binding states for the Dashboard.
#[derive(Debug, Clone, Serialize)]
pub struct SchedulerStatus {
    pub queued_requests: usize,
    pub max_queue_depth: usize,
    pub total_bindings: usize,
    pub ready_count: usize,
    pub active_count: usize,
    pub rate_limited_count: usize,
    pub cooldown_count: usize,
    pub auth_required_count: usize,
    pub offline_count: usize,
    pub error_count: usize,
}

/// Outcome reported back to the scheduler after an upstream call finishes.
#[derive(Debug, Clone)]
pub enum DispatchOutcome {
    Success {
        headers: HeaderQuotaHint,
    },
    RateLimited {
        retry_after_secs: u64,
        headers: HeaderQuotaHint,
        reason: String,
    },
    Cooldown {
        secs: u64,
        reason: String,
    },
    AuthRequired {
        reason: String,
    },
    Offline {
        reason: String,
    },
    TransientError {
        reason: String,
    },
}

/// Rate-limit and quota hints parsed from upstream HTTP response headers.
#[derive(Debug, Clone, Default)]
pub struct HeaderQuotaHint {
    pub rpm_remaining: Option<i64>,
    pub tpm_remaining: Option<i64>,
    pub rpm_limit: Option<i64>,
    pub tpm_limit: Option<i64>,
    pub window_5h_used_pct: Option<f64>,
    pub window_5h_reset_at: Option<String>,
    pub window_7d_used_pct: Option<f64>,
    pub window_7d_reset_at: Option<String>,
}

/// RAII lease returned by `ResourceScheduler::acquire_slot`. Automatically releases active count
/// if dropped without calling `finish`.
pub struct SlotLease {
    pub binding: CodexBinding,
    scheduler: ResourceScheduler,
    released: bool,
}

impl SlotLease {
    pub async fn finish(mut self, outcome: DispatchOutcome) {
        self.released = true;
        self.scheduler
            .report_outcome(&self.binding.id, outcome)
            .await;
    }
}

impl Drop for SlotLease {
    fn drop(&mut self) {
        if !self.released {
            let sched = self.scheduler.clone();
            let bid = self.binding.id.clone();
            tokio::spawn(async move {
                sched.release_only(&bid).await;
            });
        }
    }
}

/// Coordinates resource selection, FSM transitions, session affinity, and bounded queuing.
#[derive(Clone)]
pub struct ResourceScheduler {
    db: Database,
    cfg: AppConfig,
    alloc_lock: Arc<Mutex<()>>,
    notify: Arc<Notify>,
    queued: Arc<AtomicUsize>,
}

impl ResourceScheduler {
    pub fn new(db: Database, cfg: AppConfig) -> Self {
        Self {
            db,
            cfg,
            alloc_lock: Arc::new(Mutex::new(())),
            notify: Arc::new(Notify::new()),
            queued: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Reconcile expired cooldowns/rate-limits back to `READY`.
    pub async fn reconcile_cooldowns(&self) -> Result<usize> {
        let _guard = self.alloc_lock.lock().await;
        let now = Database::now_iso();
        let mut recovered = 0usize;
        for b in self.db.list_bindings()? {
            if matches!(
                b.scheduler_state,
                SchedulerState::RateLimited | SchedulerState::Cooldown
            ) {
                let due = b
                    .cooldown_until
                    .as_deref()
                    .map(|t| t <= now.as_str())
                    .unwrap_or(true);
                if due {
                    let next_state = if b.active_requests > 0 {
                        SchedulerState::Active
                    } else {
                        SchedulerState::Ready
                    };
                    self.db
                        .update_binding_state(&b.id, next_state, None, 0, None)?;
                    recovered += 1;
                }
            }
        }
        if recovered > 0 {
            self.notify.notify_waiters();
        }
        Ok(recovered)
    }

    /// Acquire an execution slot for a request, queuing up to `max_queue_depth` / `queue_wait_timeout_ms`.
    pub async fn acquire_slot(&self, req: &AcquireRequest) -> Result<SlotLease> {
        let conn_cfg = self
            .db
            .get_connection_settings(&self.cfg)
            .unwrap_or_else(|_| ConnectionSettings::from_app_config(&self.cfg));
        let cur_q = self.queued.fetch_add(1, Ordering::SeqCst) + 1;
        if cur_q > conn_cfg.max_queue_depth {
            self.queued.fetch_sub(1, Ordering::SeqCst);
            bail!("scheduler queue full (depth {})", conn_cfg.max_queue_depth);
        }

        let _q_guard = QueueCounterGuard(self.queued.clone());
        let deadline = Instant::now() + Duration::from_millis(conn_cfg.queue_wait_timeout_ms);

        loop {
            let _ = self.reconcile_cooldowns().await;
            match self.try_pick_and_reserve(req).await? {
                PickOutcome::Acquired(binding) => {
                    return Ok(SlotLease {
                        binding,
                        scheduler: self.clone(),
                        released: false,
                    });
                }
                PickOutcome::NoCompatibleResources(msg) => {
                    bail!("{msg}");
                }
                PickOutcome::WaitRetry => {
                    let now = Instant::now();
                    if now >= deadline {
                        bail!(
                            "timed out waiting in resource queue ({} ms)",
                            conn_cfg.queue_wait_timeout_ms
                        );
                    }
                    let wait_for = (deadline - now).min(Duration::from_millis(500));
                    let _ = tokio::time::timeout(wait_for, self.notify.notified()).await;
                }
            }
        }
    }

    async fn try_pick_and_reserve(&self, req: &AcquireRequest) -> Result<PickOutcome> {
        let _guard = self.alloc_lock.lock().await;
        let conn_cfg = self
            .db
            .get_connection_settings(&self.cfg)
            .unwrap_or_else(|_| ConnectionSettings::from_app_config(&self.cfg));
        let bindings = self.db.list_bindings()?;
        let nodes: HashMap<String, _> = self
            .db
            .list_nodes()?
            .into_iter()
            .map(|n| (n.id.clone(), n))
            .collect();
        let profiles: HashMap<String, _> = self
            .db
            .list_profiles()?
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();
        let quotas: HashMap<String, QuotaSnapshot> = self
            .db
            .list_quotas()?
            .into_iter()
            .map(|q| (q.binding_id.clone(), q))
            .collect();

        let allowed_set: Option<HashSet<&str>> = if req.allowed_binding_ids.is_empty() {
            None
        } else {
            Some(req.allowed_binding_ids.iter().map(|s| s.as_str()).collect())
        };
        let excluded: HashSet<&str> = req.exclude_binding_ids.iter().map(|s| s.as_str()).collect();
        let is_explicit_pin = req.pinned_binding_id.is_some() || req.pinned_cage_id.is_some();

        // Filter bindings matching caller pins, client ACL, and Cockpit plan restrictions.
        let scoped: Vec<CodexBinding> = bindings
            .into_iter()
            .filter(|b| !excluded.contains(b.id.as_str()))
            .filter(|b| {
                if let Some(ref pid) = req.pinned_binding_id {
                    return &b.id == pid;
                }
                true
            })
            .filter(|b| {
                if let Some(ref cid) = req.pinned_cage_id {
                    return &b.cage_id == cid;
                }
                true
            })
            .filter(|b| {
                if let Some(ref set) = allowed_set {
                    return set.contains(b.id.as_str());
                }
                true
            })
            .filter(|b| {
                if !is_explicit_pin && conn_cfg.restrict_free_accounts {
                    return !b.plan.eq_ignore_ascii_case("free");
                }
                true
            })
            .collect();

        if scoped.is_empty() {
            return Ok(PickOutcome::NoCompatibleResources(
                "no Codex bindings configured matching request scope".to_string(),
            ));
        }

        // Determine if caller has an active Session Affinity binding.
        let sticky_id = if conn_cfg.session_affinity_enabled {
            match req.session_key.as_deref() {
                Some(sk) => self.db.get_session_affinity(sk)?,
                None => None,
            }
        } else {
            None
        };

        // Determine pool policy: when unpinned, prefer `pool_eligible` bindings (e.g. API Keys),
        // falling back to all scoped bindings only when no pool_eligible binding exists.
        let has_pool = scoped.iter().any(|b| b.pool_eligible);
        let candidates: Vec<&CodexBinding> = if is_explicit_pin || !has_pool {
            scoped.iter().collect()
        } else {
            scoped.iter().filter(|b| b.pool_eligible).collect()
        };

        // Check if sticky binding is eligible right now or temporarily cooling down.
        if let Some(ref sid) = sticky_id {
            if let Some(sb) = candidates.iter().find(|b| &b.id == sid) {
                let sticky_hard_exhausted = !is_explicit_pin && is_hard_exhausted(sb, &quotas);
                if !sticky_hard_exhausted && is_slot_available(sb, &profiles, &nodes) {
                    return Ok(PickOutcome::Acquired(self.reserve_binding(
                        sb,
                        req.session_key.as_deref(),
                        &conn_cfg,
                    )?));
                }
                if !sticky_hard_exhausted {
                    let should_wait = match sb.scheduler_state {
                        SchedulerState::Active => true,
                        SchedulerState::RateLimited | SchedulerState::Cooldown => sb
                            .cooldown_until
                            .as_deref()
                            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                            .map(|dt| (dt.with_timezone(&Utc) - Utc::now()).num_seconds() <= 5)
                            .unwrap_or(false),
                        _ => false,
                    };
                    if should_wait {
                        // Hold conversation affinity briefly instead of breaking server-side state.
                        return Ok(PickOutcome::WaitRetry);
                    }
                }
            }
        }

        let mut ready_list: Vec<&&CodexBinding> = candidates
            .iter()
            .filter(|b| is_slot_available(b, &profiles, &nodes))
            .filter(|b| is_explicit_pin || !is_below_auto_switch_threshold(b, &quotas, &conn_cfg))
            .filter(|b| is_explicit_pin || !is_hard_exhausted(b, &quotas))
            .collect();

        if ready_list.is_empty() {
            // If every candidate only tripped soft quota threshold, allow best remaining unless another is waiting.
            ready_list = candidates
                .iter()
                .filter(|b| is_slot_available(b, &profiles, &nodes))
                .filter(|b| is_explicit_pin || !is_hard_exhausted(b, &quotas))
                .collect();
        }

        if ready_list.is_empty() {
            let any_waitable = candidates.iter().any(|b| {
                matches!(
                    b.scheduler_state,
                    SchedulerState::Active
                        | SchedulerState::RateLimited
                        | SchedulerState::Cooldown
                )
            });
            if any_waitable {
                return Ok(PickOutcome::WaitRetry);
            }
            return Ok(PickOutcome::NoCompatibleResources(
                "all matching Codex bindings are AUTH_REQUIRED, OFFLINE, or ERROR".to_string(),
            ));
        }

        ready_list.sort_by_key(|b| {
            let api_rank = if b.auth_type == AuthType::ApiKey { 0 } else { 1 };
            let latency = profiles
                .get(&b.cage_id)
                .and_then(|p| p.active_node_id.as_ref())
                .and_then(|nid| nodes.get(nid))
                .and_then(|n| n.latency_ms)
                .unwrap_or(9_999);
            let now = Utc::now();
            let (used_5h, used_7d) = quotas
                .get(&b.id)
                .map(|q| {
                    (
                        pct_sort_key(effective_used_pct(
                            q.window_5h_used_pct,
                            q.window_5h_reset_at.as_deref(),
                            now,
                        )),
                        pct_sort_key(effective_used_pct(
                            q.window_7d_used_pct,
                            q.window_7d_reset_at.as_deref(),
                            now,
                        )),
                    )
                })
                .unwrap_or((0, 0));
            match conn_cfg.routing_strategy.as_str() {
                "quota_first" => (used_5h, b.fail_streak as i64, used_7d, b.active_requests as i64, api_rank, latency),
                "round_robin" => (b.active_requests as i64, b.fail_streak as i64, used_5h, used_7d, api_rank, latency),
                _ => (api_rank, b.active_requests as i64, b.fail_streak as i64, used_5h, used_7d, latency),
            }
        });

        let chosen = **ready_list.first().expect("non-empty ready_list");
        Ok(PickOutcome::Acquired(self.reserve_binding(
            chosen,
            req.session_key.as_deref(),
            &conn_cfg,
        )?))
    }

    fn reserve_binding(
        &self,
        b: &CodexBinding,
        session_key: Option<&str>,
        conn_cfg: &ConnectionSettings,
    ) -> Result<CodexBinding> {
        let next_active = b.active_requests + 1;
        self.db.set_binding_active_requests(&b.id, next_active)?;
        self.db.update_binding_state(
            &b.id,
            SchedulerState::Active,
            b.cooldown_until.as_deref(),
            b.fail_streak,
            b.last_error.as_deref(),
        )?;
        if conn_cfg.session_affinity_enabled {
            if let Some(sk) = session_key {
                let ttl = conn_cfg.session_affinity_ttl_mins.max(1) as i64;
                let exp = (Utc::now() + ChronoDuration::minutes(ttl)).to_rfc3339();
                let _ = self.db.set_session_affinity(sk, &b.id, &exp);
            }
        }
        let mut out = b.clone();
        out.active_requests = next_active;
        out.scheduler_state = SchedulerState::Active;
        Ok(out)
    }

    async fn release_only(&self, binding_id: &str) {
        let _guard = self.alloc_lock.lock().await;
        if let Ok(Some((b, _))) = self.db.get_binding_with_secret_id(binding_id) {
            let next_active = b.active_requests.saturating_sub(1);
            let _ = self.db.set_binding_active_requests(&b.id, next_active);
            if b.scheduler_state == SchedulerState::Active && next_active == 0 {
                let _ = self
                    .db
                    .update_binding_state(&b.id, SchedulerState::Ready, None, b.fail_streak, None);
            }
        }
        self.notify.notify_waiters();
    }

    /// Update binding FSM and quota snapshot after request completion.
    pub async fn report_outcome(&self, binding_id: &str, outcome: DispatchOutcome) {
        let _guard = self.alloc_lock.lock().await;
        let Ok(Some((b, _))) = self.db.get_binding_with_secret_id(binding_id) else {
            return;
        };
        let next_active = b.active_requests.saturating_sub(1);
        let _ = self.db.set_binding_active_requests(&b.id, next_active);

        match outcome {
            DispatchOutcome::Success { headers } => {
                let quota_exhausted = headers.window_5h_used_pct.is_some_and(|v| v >= 100.0)
                    || headers.window_7d_used_pct.is_some_and(|v| v >= 100.0);
                if next_active == 0 && quota_exhausted {
                    let until = quota_cooldown_until(&headers, 60, Utc::now()).to_rfc3339();
                    let _ = self.db.update_binding_state(
                        &b.id,
                        SchedulerState::RateLimited,
                        Some(&until),
                        0,
                        Some("quota window exhausted; parked until reset"),
                    );
                } else {
                    let next_state = if next_active > 0 {
                        SchedulerState::Active
                    } else {
                        SchedulerState::Ready
                    };
                    let _ = self
                        .db
                        .update_binding_state(&b.id, next_state, None, 0, None);
                }
                self.save_quota_hint(&b.id, &headers);
            }
            DispatchOutcome::RateLimited {
                retry_after_secs,
                headers,
                reason,
            } => {
                let until = quota_cooldown_until(&headers, retry_after_secs, Utc::now()).to_rfc3339();
                let _ = self.db.update_binding_state(
                    &b.id,
                    SchedulerState::RateLimited,
                    Some(&until),
                    b.fail_streak + 1,
                    Some(&reason),
                );
                self.save_quota_hint(&b.id, &headers);
                self.emit_event("WARN", Some(&b.cage_id), Some(&b.id), &reason);
            }
            DispatchOutcome::Cooldown { secs, reason } => {
                let until = (Utc::now() + ChronoDuration::seconds(secs.max(5) as i64)).to_rfc3339();
                let _ = self.db.update_binding_state(
                    &b.id,
                    SchedulerState::Cooldown,
                    Some(&until),
                    b.fail_streak + 1,
                    Some(&reason),
                );
                self.emit_event("WARN", Some(&b.cage_id), Some(&b.id), &reason);
            }
            DispatchOutcome::AuthRequired { reason } => {
                let _ = self.db.update_binding_state(
                    &b.id,
                    SchedulerState::AuthRequired,
                    None,
                    b.fail_streak + 1,
                    Some(&reason),
                );
                self.emit_event("ERROR", Some(&b.cage_id), Some(&b.id), &reason);
            }
            DispatchOutcome::Offline { reason } => {
                let _ = self.db.update_binding_state(
                    &b.id,
                    SchedulerState::Offline,
                    None,
                    b.fail_streak + 1,
                    Some(&reason),
                );
                self.emit_event("ERROR", Some(&b.cage_id), Some(&b.id), &reason);
            }
            DispatchOutcome::TransientError { reason } => {
                let disable_cooling = self
            .db
            .get_connection_settings(&self.cfg)
            .map(|c| c.disable_cooling)
            .unwrap_or(false);
        let streak = b.fail_streak + 1;
                if streak >= 6 {
                    let _ = self.db.update_binding_state(
                        &b.id,
                        SchedulerState::Error,
                        None,
                        streak,
                        Some(&reason),
                    );
                    self.emit_event("ERROR", Some(&b.cage_id), Some(&b.id), &reason);
                } else if !disable_cooling && streak >= 3 {
                    let until = (Utc::now() + ChronoDuration::seconds(15)).to_rfc3339();
                    let _ = self.db.update_binding_state(
                        &b.id,
                        SchedulerState::Cooldown,
                        Some(&until),
                        streak,
                        Some(&reason),
                    );
                } else {
                    let next_state = if next_active > 0 {
                        SchedulerState::Active
                    } else {
                        SchedulerState::Ready
                    };
                    let _ = self.db.update_binding_state(
                        &b.id,
                        next_state,
                        None,
                        streak,
                        Some(&reason),
                    );
                }
            }
        }
        self.notify.notify_waiters();
    }

    fn save_quota_hint(&self, binding_id: &str, h: &HeaderQuotaHint) {
        if h.rpm_remaining.is_none()
            && h.tpm_remaining.is_none()
            && h.window_5h_used_pct.is_none()
            && h.window_7d_used_pct.is_none()
        {
            return;
        }
        let snap = QuotaSnapshot {
            binding_id: binding_id.to_string(),
            window_5h_used_pct: h.window_5h_used_pct,
            window_5h_reset_at: h.window_5h_reset_at.clone(),
            window_7d_used_pct: h.window_7d_used_pct,
            window_7d_reset_at: h.window_7d_reset_at.clone(),
            rpm_remaining: h.rpm_remaining,
            tpm_remaining: h.tpm_remaining,
            rpm_limit: h.rpm_limit,
            tpm_limit: h.tpm_limit,
            source: "headers".to_string(),
            updated_at: Database::now_iso(),
        };
        let _ = self.db.upsert_quota(&snap);
    }

    fn emit_event(&self, level: &str, cage_id: Option<&str>, binding_id: Option<&str>, msg: &str) {
        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: level.to_string(),
            module: "scheduler".to_string(),
            cage_id: cage_id.map(|s| s.to_string()),
            binding_id: binding_id.map(|s| s.to_string()),
            message: msg.to_string(),
            created_at: Database::now_iso(),
        });
    }

    /// Return aggregated counts by FSM state and current queue depth.
    pub fn status(&self) -> Result<SchedulerStatus> {
        let list = self.db.list_bindings()?;
        let max_queue_depth = self
            .db
            .get_connection_settings(&self.cfg)
            .map(|c| c.max_queue_depth)
            .unwrap_or(self.cfg.max_queue_depth);
        let mut st = SchedulerStatus {
            queued_requests: self.queued.load(Ordering::Relaxed),
            max_queue_depth,
            total_bindings: list.len(),
            ready_count: 0,
            active_count: 0,
            rate_limited_count: 0,
            cooldown_count: 0,
            auth_required_count: 0,
            offline_count: 0,
            error_count: 0,
        };
        for b in list {
            match b.scheduler_state {
                SchedulerState::Ready => st.ready_count += 1,
                SchedulerState::Active => st.active_count += 1,
                SchedulerState::RateLimited => st.rate_limited_count += 1,
                SchedulerState::Cooldown => st.cooldown_count += 1,
                SchedulerState::AuthRequired => st.auth_required_count += 1,
                SchedulerState::Offline => st.offline_count += 1,
                SchedulerState::Error => st.error_count += 1,
            }
        }
        Ok(st)
    }
}

enum PickOutcome {
    Acquired(CodexBinding),
    WaitRetry,
    NoCompatibleResources(String),
}

struct QueueCounterGuard(Arc<AtomicUsize>);
impl Drop for QueueCounterGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn is_slot_available(
    b: &CodexBinding,
    profiles: &HashMap<String, crate::models::CageProfile>,
    nodes: &HashMap<String, crate::models::NetworkNode>,
) -> bool {
    if !matches!(b.scheduler_state, SchedulerState::Ready | SchedulerState::Active) {
        return false;
    }
    if b.active_requests >= b.concurrency_limit.max(1) {
        return false;
    }
    if let Some(prof) = profiles.get(&b.cage_id) {
        if let Some(ref nid) = prof.active_node_id {
            if let Some(node) = nodes.get(nid) {
                if node.status == NodeStatus::Dead {
                    return false;
                }
            }
        }
    }
    true
}

pub fn effective_used_pct(
    used: Option<f64>,
    reset_at: Option<&str>,
    now: chrono::DateTime<Utc>,
) -> Option<f64> {
    if let Some(reset) = reset_at.and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()) {
        if reset.with_timezone(&Utc) <= now {
            return Some(0.0);
        }
    }
    used
}

fn pct_sort_key(used: Option<f64>) -> i64 {
    (used.unwrap_or(0.0).max(0.0) * 100.0).round() as i64
}

fn is_hard_exhausted(b: &CodexBinding, quotas: &HashMap<String, QuotaSnapshot>) -> bool {
    let Some(q) = quotas.get(&b.id) else {
        return false;
    };
    let now = Utc::now();
    effective_used_pct(q.window_5h_used_pct, q.window_5h_reset_at.as_deref(), now)
        .is_some_and(|v| v >= 99.5)
        || effective_used_pct(q.window_7d_used_pct, q.window_7d_reset_at.as_deref(), now)
            .is_some_and(|v| v >= 99.5)
}

fn future_reset(reset_at: Option<&str>, now: chrono::DateTime<Utc>) -> Option<chrono::DateTime<Utc>> {
    reset_at
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .filter(|dt| *dt > now)
}

fn quota_cooldown_until(
    headers: &HeaderQuotaHint,
    base_secs: u64,
    now: chrono::DateTime<Utc>,
) -> chrono::DateTime<Utc> {
    let mut until = now + ChronoDuration::seconds(base_secs.max(5) as i64);
    if headers.window_5h_used_pct.is_some_and(|v| v >= 99.5) {
        if let Some(reset) = future_reset(headers.window_5h_reset_at.as_deref(), now) {
            let target = reset.min(now + ChronoDuration::hours(6));
            until = until.max(target);
        }
    }
    if headers.window_7d_used_pct.is_some_and(|v| v >= 99.5) {
        if let Some(reset) = future_reset(headers.window_7d_reset_at.as_deref(), now) {
            let target = reset.min(now + ChronoDuration::seconds(3600));
            until = until.max(target);
        }
    }
    until
}

fn is_below_auto_switch_threshold(
    b: &CodexBinding,
    quotas: &HashMap<String, QuotaSnapshot>,
    cfg: &ConnectionSettings,
) -> bool {
    if !cfg.auto_switch_enabled {
        return false;
    }
    let Some(q) = quotas.get(&b.id) else {
        return false;
    };
    let now = Utc::now();
    if let Some(u5) = effective_used_pct(
        q.window_5h_used_pct,
        q.window_5h_reset_at.as_deref(),
        now,
    ) {
        if (100.0 - u5) <= cfg.auto_switch_5h_threshold_pct {
            return true;
        }
    }
    if let Some(u7) = effective_used_pct(
        q.window_7d_used_pct,
        q.window_7d_reset_at.as_deref(),
        now,
    ) {
        if (100.0 - u7) <= cfg.auto_switch_weekly_threshold_pct {
            return true;
        }
    }
    false
}
