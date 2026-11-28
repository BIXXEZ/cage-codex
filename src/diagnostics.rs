use anyhow::{Context, Result};
use serde::Deserialize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::cdp;
use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{AppEvent, CageProfile, DiagVerdict, NetworkDiagnostic};
use crate::node_manager::extract_ip_from_echo;
use crate::profile_manager::ProfileManager;

/// JS probe executed inside the live Chromium browser context to inspect Exit IP,
/// WebRTC ICE candidates, regional globals, and target reachability.
const JS_DIAG_PROBE: &str = r#"
(async (ipUrl, targetUrl) => {
  const out = {
    exit_ip: null,
    ip_error: null,
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone || '',
    lang: navigator.language || '',
    languages: Array.isArray(navigator.languages) ? navigator.languages : [],
    webrtc_candidates: [],
    target_reachable: false,
    latency_ms: null
  };

  try {
    const t0 = performance.now();
    const r = await fetch(ipUrl, { cache: 'no-store' });
    const txt = await r.text();
    out.latency_ms = Math.round(performance.now() - t0);
    try {
      const j = JSON.parse(txt);
      out.exit_ip = j.ip || txt.trim();
    } catch (_) {
      out.exit_ip = txt.trim();
    }
  } catch (e) {
    out.ip_error = String(e);
  }

  try {
    const pc = new RTCPeerConnection({ iceServers: [{ urls: 'stun:stun.l.google.com:19302' }] });
    pc.createDataChannel('diag');
    pc.onicecandidate = (ev) => {
      if (ev && ev.candidate && ev.candidate.candidate) {
        out.webrtc_candidates.push(ev.candidate.candidate);
      }
    };
    const offer = await pc.createOffer();
    await pc.setLocalDescription(offer);
    await new Promise((r) => setTimeout(r, 2200));
    pc.close();
  } catch (e) {
    out.webrtc_candidates.push('ERR:' + String(e));
  }

  try {
    const r2 = await fetch(targetUrl, { method: 'GET', mode: 'no-cors', cache: 'no-store' });
    out.target_reachable = !!r2;
  } catch (_) {
    out.target_reachable = false;
  }

  return out;
})
"#;

#[derive(Debug, Deserialize)]
struct BrowserProbeOutput {
    exit_ip: Option<String>,
    ip_error: Option<String>,
    tz: String,
    lang: String,
    #[allow(dead_code)]
    languages: Vec<String>,
    webrtc_candidates: Vec<String>,
    target_reachable: bool,
    latency_ms: Option<i64>,
}

/// Runs live browser & proxy diagnostics for isolated cages.
#[derive(Clone)]
pub struct DiagnosticsEngine {
    db: Database,
    cfg: AppConfig,
    profiles: ProfileManager,
    host_real_ip: Arc<RwLock<Option<String>>>,
}

impl DiagnosticsEngine {
    pub fn new(db: Database, cfg: AppConfig, profiles: ProfileManager) -> Self {
        Self {
            db,
            cfg,
            profiles,
            host_real_ip: Arc::new(RwLock::new(None)),
        }
    }

    /// Detect the host's direct unproxied public IP once so leak checks can assert it never appears.
    pub async fn detect_host_real_ip(&self) -> Option<String> {
        if let Some(ip) = self.host_real_ip.read().await.clone() {
            return Some(ip);
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .ok()?;
        let body = client.get(&self.cfg.ip_echo_url).send().await.ok()?.text().await.ok()?;
        let ip = extract_ip_from_echo(&body)?;
        *self.host_real_ip.write().await = Some(ip.clone());
        Some(ip)
    }

    /// Execute full live Network Diagnostics inside the profile's running browser.
    pub async fn run_for_cage(&self, cage_id: &str) -> Result<NetworkDiagnostic> {
        let prof = self.profiles.launch_profile(cage_id).await?;
        let real_ip = self.detect_host_real_ip().await;

        let expected_ip = match prof.active_node_id.as_deref() {
            Some(nid) => self
                .db
                .get_node(nid)?
                .map(|(n, _)| n.exit_ip_observed.unwrap_or(n.host)),
            None => None,
        };

        let diag_url = format!(
            "http://{}:{}/diag/{}",
            self.cfg.bind_host, self.cfg.listen_port, prof.id
        );
        // Ensure diagnostic page is open in browser.
        let pages = cdp::list_pages(prof.cdp_port).await.unwrap_or_default();
        let has_diag_tab = pages.iter().any(|p| {
            p.get("url")
                .and_then(|u| u.as_str())
                .map(|u| u.contains(&format!("/diag/{}", prof.id)))
                .unwrap_or(false)
        });
        if !has_diag_tab {
            let _ = cdp::open_url_in_browser(prof.cdp_port, &diag_url).await;
            tokio::time::sleep(Duration::from_millis(800)).await;
        }

        let target_url = format!("{}/.well-known/openid-configuration", self.cfg.openai_auth_base);
        let expr = format!(
            "({JS_DIAG_PROBE})({}, {})",
            serde_json::to_string(&self.cfg.ip_echo_url)?,
            serde_json::to_string(&target_url)?
        );

        let t0 = Instant::now();
        let raw_val = cdp::evaluate_js_in_page(
            prof.cdp_port,
            Some(&format!("/diag/{}", prof.id)),
            Some(&prof.env_config),
            &expr,
        )
        .await
        .context("execute live JS diagnostics via CDP")?;

        let probe: BrowserProbeOutput = serde_json::from_value(raw_val)
            .context("decode browser diagnostic probe result")?;

        let exit_ip = probe.exit_ip.clone();
        let ip_match = match (&expected_ip, &exit_ip) {
            (Some(exp), Some(act)) => {
                // If upstream host is an IP, compare directly; if hostname, match observed IP != real_ip.
                if exp.parse::<std::net::IpAddr>().is_ok() {
                    exp == act
                } else {
                    Some(act) != real_ip.as_ref()
                }
            }
            (None, Some(_)) => true,
            _ => false,
        };

        let webrtc_leak = probe.webrtc_candidates.iter().any(|c| {
            if c.starts_with("ERR:") {
                return false;
            }
            if let Some(ref rip) = real_ip {
                if c.contains(rip) {
                    return true;
                }
            }
            // Any non-empty srflx/host IP that differs from assigned exit IP indicates a leak risk.
            if let Some(ref ex) = exit_ip {
                !c.contains(ex)
            } else {
                true
            }
        });

        let dns_leak = match (&real_ip, &exit_ip) {
            (Some(rip), Some(ex)) if expected_ip.is_some() => rip == ex,
            (_, None) => true,
            _ => false,
        };

        let tz_match = probe.tz == prof.env_config.timezone;
        let expected_lang_prefix = prof
            .env_config
            .lang
            .split('-')
            .next()
            .unwrap_or("en")
            .to_ascii_lowercase();
        let lang_match = probe
            .lang
            .to_ascii_lowercase()
            .starts_with(&expected_lang_prefix);

        let mut issues = Vec::new();
        if !ip_match {
            issues.push(format!(
                "Exit IP mismatch (got {:?}, expected {:?})",
                exit_ip, expected_ip
            ));
        }
        if webrtc_leak {
            issues.push("WebRTC candidate leak detected".to_string());
        }
        if dns_leak {
            issues.push("DNS/egress matches host real IP or failed lookup".to_string());
        }
        if !tz_match {
            issues.push(format!(
                "Timezone mismatch (got {}, expected {})",
                probe.tz, prof.env_config.timezone
            ));
        }
        if !lang_match {
            issues.push(format!(
                "Language mismatch (got {}, expected {})",
                probe.lang, prof.env_config.lang
            ));
        }
        if !probe.target_reachable {
            issues.push("Target OAuth endpoint unreachable from browser".to_string());
        }
        if let Some(ref err) = probe.ip_error {
            issues.push(format!("IP probe error: {err}"));
        }

        let verdict = if !ip_match || webrtc_leak || dns_leak || !probe.target_reachable {
            DiagVerdict::Fail
        } else if !tz_match || !lang_match {
            DiagVerdict::Warn
        } else {
            DiagVerdict::Pass
        };

        let summary = if issues.is_empty() {
            format!(
                "ALL CHECKS PASSED: Exit IP {} ({} ms)",
                exit_ip.as_deref().unwrap_or("?"),
                probe.latency_ms.unwrap_or_else(|| t0.elapsed().as_millis() as i64)
            )
        } else {
            issues.join("; ")
        };

        let diag = NetworkDiagnostic {
            id: format!("diag_{}", Uuid::new_v4().simple()),
            cage_id: prof.id.clone(),
            node_id: prof.active_node_id.clone(),
            exit_ip,
            expected_ip,
            ip_match,
            webrtc_candidates: probe.webrtc_candidates,
            webrtc_leak,
            dns_leak,
            tz_actual: Some(probe.tz),
            lang_actual: Some(probe.lang),
            tz_match,
            lang_match,
            target_reachable: probe.target_reachable,
            latency_ms: probe.latency_ms,
            verdict,
            summary: summary.clone(),
            checked_at: Database::now_iso(),
        };

        self.db.insert_diagnostic(&diag)?;
        self.db.set_profile_last_diag(&prof.id, &diag.id)?;
        let _ = self.db.insert_event(&AppEvent {
            id: format!("ev_{}", Uuid::new_v4().simple()),
            level: match verdict {
                DiagVerdict::Pass => "INFO",
                DiagVerdict::Warn => "WARN",
                DiagVerdict::Fail => "ERROR",
            }
            .to_string(),
            module: "diagnostics".to_string(),
            cage_id: Some(prof.id.clone()),
            binding_id: None,
            message: format!("Diagnostics [{}]: {}", verdict.as_str(), summary),
            created_at: Database::now_iso(),
        });

        Ok(diag)
    }

    /// Render the self-contained diagnostic HTML page opened automatically in the profile browser.
    pub fn render_diagnostic_html(
        &self,
        prof: &CageProfile,
        latest: Option<&NetworkDiagnostic>,
    ) -> String {
        let latest_json = serde_json::to_string(&latest).unwrap_or_else(|_| "null".to_string());
        let name = html_escape(&prof.display_name);
        let slug = html_escape(&prof.slug);
        let expected_tz = html_escape(&prof.env_config.timezone);
        let expected_lang = html_escape(&prof.env_config.lang);
        let cage_id = html_escape(&prof.id);
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>CAGE CODEX Diagnostics — {name}</title>
  <style>
    body {{ font-family: system-ui, -apple-system, sans-serif; background: #0d1117; color: #e6edf3; margin: 0; padding: 28px; }}
    .card {{ max-width: 780px; margin: 0 auto; background: #161b22; border: 1px solid #30363d; border-radius: 12px; padding: 24px; }}
    h1 {{ margin: 0 0 6px; font-size: 20px; }}
    .meta {{ color: #8b949e; font-size: 13px; margin-bottom: 18px; }}
    .grid {{ display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }}
    .item {{ background: #0d1117; border: 1px solid #21262d; border-radius: 8px; padding: 12px; }}
    .label {{ font-size: 11px; color: #8b949e; text-transform: uppercase; letter-spacing: .04em; }}
    .val {{ font-size: 14px; font-weight: 600; margin-top: 4px; word-break: break-all; }}
    .badge {{ display: inline-block; padding: 4px 10px; border-radius: 999px; font-size: 12px; font-weight: 700; }}
    .PASS {{ background: #132a1d; color: #3fb950; border: 1px solid #238636; }}
    .WARN {{ background: #2b2111; color: #d29922; border: 1px solid #9e6a03; }}
    .FAIL {{ background: #311618; color: #f85149; border: 1px solid #da3633; }}
    button {{ margin-top: 16px; background: #238636; color: #fff; border: 0; padding: 9px 16px; border-radius: 8px; font-weight: 600; cursor: pointer; }}
    pre {{ background: #0d1117; border: 1px solid #21262d; padding: 12px; border-radius: 8px; font-size: 12px; overflow-x: auto; }}
  </style>
</head>
<body>
  <div class="card">
    <h1>CAGE CODEX — Network &amp; Environment Diagnostics</h1>
    <div class="meta">Profile: <b>{name}</b> (<code>{slug}</code>) · Expected: <code>{expected_tz}</code> / <code>{expected_lang}</code></div>
    <div id="status-line">Loading latest diagnostic report...</div>
    <div class="grid" id="grid" style="margin-top: 14px;"></div>
    <button onclick="runDiag()">Re-run Live Diagnostics</button>
    <pre id="raw" style="margin-top: 14px;"></pre>
  </div>
  <script>
    const INITIAL = {latest_json};
    function render(d) {{
      if (!d) {{
        document.getElementById('status-line').innerHTML = '<span class="badge WARN">PENDING</span> Click "Re-run Live Diagnostics" or wait for orchestrator.';
        return;
      }}
      document.getElementById('status-line').innerHTML = '<span class="badge ' + d.verdict + '">' + d.verdict + '</span> ' + d.summary;
      const rows = [
        ['Exit IP', (d.exit_ip || '—') + (d.ip_match ? ' (MATCH)' : ' (MISMATCH vs ' + (d.expected_ip || '?') + ')')],
        ['WebRTC Leak', d.webrtc_leak ? 'LEAK DETECTED' : 'CLEAN (' + (d.webrtc_candidates || []).length + ' candidates)'],
        ['DNS Routing', d.dns_leak ? 'LEAK / FAILED' : 'PROXIED OK'],
        ['Timezone / Lang', (d.tz_actual || '?') + ' / ' + (d.lang_actual || '?')],
        ['Latency', d.latency_ms != null ? d.latency_ms + ' ms' : '—'],
        ['Target Reachable', d.target_reachable ? 'YES' : 'NO']
      ];
      document.getElementById('grid').innerHTML = rows.map(r =>
        '<div class="item"><div class="label">' + r[0] + '</div><div class="val">' + r[1] + '</div></div>'
      ).join('');
      document.getElementById('raw').textContent = JSON.stringify(d, null, 2);
    }}
    async function runDiag() {{
      document.getElementById('status-line').textContent = 'Running live CDP checks...';
      const r = await fetch('/api/profiles/{cage_id}/diagnostics', {{ method: 'POST' }});
      const d = await r.json();
      render(d);
    }}
    render(INITIAL);
  </script>
</body>
</html>"#
        )
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
