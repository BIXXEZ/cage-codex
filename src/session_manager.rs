use anyhow::{Context, Result};
use uuid::Uuid;

use crate::cdp;
use crate::db::Database;
use crate::models::{AppEvent, CageProfile, SessionStatus, UpdateSessionRequest};
use crate::profile_manager::ProfileManager;

/// Manages manual user browser sessions, verification timers, and session notifications.
#[derive(Clone)]
pub struct SessionManager {
    db: Database,
    profiles: ProfileManager,
}

impl SessionManager {
    pub fn new(db: Database, profiles: ProfileManager) -> Self {
        Self { db, profiles }
    }

    /// Ensure the isolated browser is running and open the official service login/recovery page
    /// inside that exact profile so the user can authenticate interactively.
    pub async fn open_login_page(&self, cage_id: &str, url: Option<&str>) -> Result<CageProfile> {
        let prof = self.profiles.launch_profile(cage_id).await?;
        let target = url
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("https://chatgpt.com/");

        cdp::open_url_in_browser(prof.cdp_port, target)
            .await
            .context("open login URL inside cage browser")?;
        let _ = cdp::apply_emulation_to_pages(prof.cdp_port, &prof.env_config).await;

        if prof.session_status == SessionStatus::Unknown || prof.session_status == SessionStatus::Expired {
            self.db.update_profile_session(
                &prof.id,
                SessionStatus::LoginRequired,
                Some("Waiting for user interactive sign-in in cage browser"),
                prof.session_timer_until.as_deref(),
            )?;
        }

        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: "INFO".to_string(),
            module: "session_manager".to_string(),
            cage_id: Some(prof.id.clone()),
            binding_id: None,
            message: format!("Opened interactive login URL ({target}) in {}", prof.slug),
            created_at: Database::now_iso(),
        });

        self.db.get_profile(&prof.id)?.context("missing profile")
    }

    /// Update session status, notes, and optional check/action reminder timer.
    pub fn update_session(&self, cage_id: &str, req: UpdateSessionRequest) -> Result<CageProfile> {
        let prof = self
            .db
            .get_profile(cage_id)?
            .with_context(|| format!("profile not found: {cage_id}"))?;

        self.db.update_profile_session(
            &prof.id,
            req.session_status,
            req.session_note.as_deref(),
            req.session_timer_until.as_deref(),
        )?;

        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: if req.session_status == SessionStatus::ActionRequired {
                "WARN"
            } else {
                "INFO"
            }
            .to_string(),
            module: "session_manager".to_string(),
            cage_id: Some(prof.id.clone()),
            binding_id: None,
            message: format!(
                "Session status for {} -> {}",
                prof.slug,
                req.session_status.as_str()
            ),
            created_at: Database::now_iso(),
        });

        self.db.get_profile(&prof.id)?.context("missing profile")
    }

    /// Inspect session timers and flag any profile whose timer elapsed as ACTION_REQUIRED.
    pub fn process_due_timers(&self) -> Result<Vec<AppEvent>> {
        let now = Database::now_iso();
        let mut emitted = Vec::new();
        for prof in self.db.list_profiles()? {
            if let Some(ref until) = prof.session_timer_until {
                if !until.is_empty()
                    && until.as_str() <= now.as_str()
                    && prof.session_status != SessionStatus::ActionRequired
                {
                    let note = prof
                        .session_note
                        .clone()
                        .unwrap_or_else(|| "Session check timer elapsed — user verification required".to_string());
                    self.db.update_profile_session(
                        &prof.id,
                        SessionStatus::ActionRequired,
                        Some(&note),
                        None,
                    )?;
                    let ev = AppEvent {
                        id: format!("ev_{}", Uuid::new_v4().simple()),
                        level: "WARN".to_string(),
                        module: "session_manager".to_string(),
                        cage_id: Some(prof.id.clone()),
                        binding_id: None,
                        message: format!("Timer expired for {} — {}", prof.slug, note),
                        created_at: now.clone(),
                    };
                    self.db.insert_event(&ev)?;
                    emitted.push(ev);
                }
            }
        }
        Ok(emitted)
    }
}
