use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{
    AppEvent, CageProfile, CreateNodeRequest, NetworkNode, NodeStatus, ProxyScheme,
    VaultSecretPayload,
};
use crate::proxy_fwd::{ForwarderHandle, UpstreamTarget};
use crate::redact::redact_secrets;

/// Manages proxy nodes, embedded per-cage forwarders, health probes, and conservative failover.
#[derive(Clone)]
pub struct NodeManager {
    db: Database,
    cfg: AppConfig,
    forwarders: Arc<Mutex<HashMap<u16, ForwarderHandle>>>,
}

impl NodeManager {
    pub fn new(db: Database, cfg: AppConfig) -> Self {
        Self {
            db,
            cfg,
            forwarders: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Create and persist a proxy node, storing credentials strictly inside the DPAPI Vault.
    pub fn create_node(&self, req: CreateNodeRequest) -> Result<NetworkNode> {
        if req.label.trim().is_empty() || req.host.trim().is_empty() || req.port == 0 {
            bail!("node label, host, and valid port are required");
        }
        let id = format!("node_{}", Uuid::new_v4().simple());
        let now = Database::now_iso();
        let has_auth = req
            .username
            .as_ref()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
            || req
                .password
                .as_ref()
                .map(|s| !s.is_empty())
                .unwrap_or(false);

        let auth_secret_id = if has_auth {
            let sec_id = format!("sec_node_{}", Uuid::new_v4().simple());
            self.db.put_secret(
                &sec_id,
                "node_auth",
                &VaultSecretPayload::NodeAuth {
                    username: req.username.unwrap_or_default(),
                    password: req.password.unwrap_or_default(),
                },
            )?;
            Some(sec_id)
        } else {
            None
        };

        let cc = {
            let trimmed = req.country.trim().to_uppercase();
            if trimmed.is_empty() { "US".to_string() } else { trimmed }
        };
        let (def_tz, def_lang) = crate::control_api::region_defaults(&cc);
        let tz_exp = if req.timezone_expected.trim().is_empty()
            || (cc != "US" && req.timezone_expected.trim() == "America/New_York")
        {
            def_tz.to_string()
        } else {
            req.timezone_expected.trim().to_string()
        };
        let lang_exp = if req.lang_expected.trim().is_empty()
            || (cc != "US" && req.lang_expected.trim() == "en-US")
        {
            def_lang.to_string()
        } else {
            req.lang_expected.trim().to_string()
        };

        let node = NetworkNode {
            id,
            label: req.label.trim().to_string(),
            scheme: req.scheme,
            host: req.host.trim().to_string(),
            port: req.port,
            has_auth,
            country: cc,
            city: req.city.trim().to_string(),
            timezone_expected: tz_exp,
            lang_expected: lang_exp,
            tier: req.tier.trim().to_string(),
            is_dedicated: req.is_dedicated,
            status: NodeStatus::Unknown,
            latency_ms: None,
            exit_ip_observed: None,
            last_checked_at: None,
            last_error: None,
            created_at: now.clone(),
            updated_at: now,
        };
        self.db.insert_node(&node, auth_secret_id.as_deref())?;
        Ok(node)
    }

    pub fn list_nodes(&self) -> Result<Vec<NetworkNode>> {
        self.db.list_nodes()
    }

    pub fn get_node(&self, id: &str) -> Result<Option<NetworkNode>> {
        Ok(self.db.get_node(id)?.map(|(n, _)| n))
    }

    pub fn delete_node(&self, id: &str) -> Result<bool> {
        self.db.delete_node(id)
    }

    /// Resolve upstream target + decrypted credentials for a node id.
    pub fn build_upstream(&self, node_id: &str) -> Result<UpstreamTarget> {
        let (node, auth_sec_id) = self
            .db
            .get_node(node_id)?
            .with_context(|| format!("network node not found: {node_id}"))?;

        let (username, password) = if let Some(sec_id) = auth_sec_id {
            match self.db.get_secret(&sec_id)? {
                Some(VaultSecretPayload::NodeAuth { username, password }) => {
                    (Some(username), Some(password))
                }
                _ => (None, None),
            }
        } else {
            (None, None)
        };

        Ok(UpstreamTarget {
            node_id: node.id,
            scheme: node.scheme,
            host: node.host,
            port: node.port,
            username,
            password,
        })
    }

    /// Ensure the built-in proxy forwarder on `cage.local_fwd_port` is up and pointed at `node_id`.
    pub async fn ensure_forwarder_for_port(&self, fwd_port: u16, node_id: Option<&str>) -> Result<()> {
        let upstream = match node_id {
            Some(nid) => Some(self.build_upstream(nid)?),
            None => None,
        };

        let mut map = self.forwarders.lock().await;
        if let Some(handle) = map.get(&fwd_port) {
            if handle.is_alive() {
                handle.set_upstream(upstream).await;
                return Ok(());
            }
            map.remove(&fwd_port);
        }

        let handle = ForwarderHandle::start(fwd_port, upstream).await?;
        map.insert(fwd_port, handle);
        Ok(())
    }

    /// Stop a cage's local forwarder cleanly.
    pub async fn stop_forwarder(&self, fwd_port: u16) {
        let mut map = self.forwarders.lock().await;
        if let Some(mut handle) = map.remove(&fwd_port) {
            handle.stop();
        }
    }

    /// Probe a single node via an isolated reqwest client routed strictly through that node.
    pub async fn probe_node(&self, node_id: &str) -> Result<NetworkNode> {
        let upstream = self.build_upstream(node_id)?;
        let proxy_url = format_proxy_url(&upstream);
        let proxy = reqwest::Proxy::all(&proxy_url)
            .with_context(|| format!("invalid proxy URL for node {}", upstream.node_id))?;

        let client = reqwest::Client::builder()
            .proxy(proxy)
            .timeout(Duration::from_secs(10))
            .connect_timeout(Duration::from_secs(6))
            .build()?;

        let t0 = Instant::now();
        match client.get(&self.cfg.ip_echo_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let body = resp.text().await.unwrap_or_default();
                let ms = t0.elapsed().as_millis() as i64;
                let ip = extract_ip_from_echo(&body);
                let status = if ms >= 3000 {
                    NodeStatus::Degraded
                } else {
                    NodeStatus::Online
                };
                self.db
                    .update_node_health(&upstream.node_id, status, Some(ms), ip.as_deref(), None)?;
                // Refine GeoIP country / city / timezone when ip_echo returns a public IP.
                if let Some(ref obs_ip) = ip {
                    if let Ok(parsed_ip) = obs_ip.parse::<std::net::IpAddr>() {
                        if !parsed_ip.is_loopback() {
                            let geo_url = format!(
                                "http://ip-api.com/json/{obs_ip}?fields=status,countryCode,city,timezone"
                            );
                            if let Ok(Ok(geo_resp)) = tokio::time::timeout(
                                Duration::from_secs(4),
                                client.get(&geo_url).send(),
                            )
                            .await
                            {
                                if geo_resp.status().is_success() {
                                    if let Ok(v) = geo_resp.json::<serde_json::Value>().await {
                                        if v.get("status").and_then(|x| x.as_str()) == Some("success") {
                                            if let Some(cc) = v.get("countryCode").and_then(|x| x.as_str()) {
                                                let cc_up = cc.trim().to_ascii_uppercase();
                                                let (def_tz, def_lang) = crate::control_api::region_defaults(&cc_up);
                                                let city = v.get("city").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
                                                let tz = v.get("timezone").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).unwrap_or(def_tz);
                                                let _ = self.db.update_node_geo(
                                                    &upstream.node_id,
                                                    &cc_up,
                                                    &city,
                                                    tz,
                                                    def_lang,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Ok(resp) => {
                let ms = t0.elapsed().as_millis() as i64;
                let msg = format!("probe HTTP {}", resp.status());
                self.db.update_node_health(
                    &upstream.node_id,
                    NodeStatus::Degraded,
                    Some(ms),
                    None,
                    Some(&msg),
                )?;
            }
            Err(err) => {
                let safe_err = redact_secrets(&err.to_string());
                self.db.update_node_health(
                    &upstream.node_id,
                    NodeStatus::Dead,
                    None,
                    None,
                    Some(&safe_err),
                )?;
            }
        }

        self.get_node(&upstream.node_id)?
            .context("node disappeared after probe")
    }

    /// Probe all configured nodes concurrently.
    pub async fn probe_all(&self) -> Result<Vec<NetworkNode>> {
        let nodes = self.db.list_nodes()?;
        let mut tasks = tokio::task::JoinSet::new();
        for node in nodes {
            let mgr = self.clone();
            tasks.spawn(async move { mgr.probe_node(&node.id).await });
        }
        let mut out = Vec::new();
        while let Some(res) = tasks.join_next().await {
            if let Ok(Ok(node)) = res {
                out.push(node);
            }
        }
        out.sort_by(|a, b| a.label.cmp(&b.label));
        Ok(out)
    }

    /// Conservative failover: keeps primary node if reachable, or falls back ONLY to an explicit
    /// backup node in the same country when `auto_failover_same_region` is enabled.
    pub async fn ensure_active_node_for_cage(&self, cage: &CageProfile) -> Result<Option<String>> {
        let Some(ref primary_id) = cage.primary_node_id else {
            self.ensure_forwarder_for_port(cage.local_fwd_port, None).await?;
            return Ok(None);
        };

        let primary = self.probe_node(primary_id).await?;
        if primary.status != NodeStatus::Dead {
            self.ensure_forwarder_for_port(cage.local_fwd_port, Some(&primary.id))
                .await?;
            return Ok(Some(primary.id));
        }

        if cage.env_config.auto_failover_same_region {
            for backup_id in &cage.backup_node_ids {
                if let Ok(Some(candidate)) = self.get_node(backup_id) {
                    if candidate.country.eq_ignore_ascii_case(&primary.country) {
                        if let Ok(probed) = self.probe_node(&candidate.id).await {
                            if probed.status != NodeStatus::Dead {
                                self.ensure_forwarder_for_port(
                                    cage.local_fwd_port,
                                    Some(&probed.id),
                                )
                                .await?;
                                let _ = self.db.insert_event(&AppEvent {
                                    id: format!("ev_{}", Uuid::new_v4().simple()),
                                    level: "WARN".to_string(),
                                    module: "node_manager".to_string(),
                                    cage_id: Some(cage.id.clone()),
                                    binding_id: None,
                                    message: format!(
                                        "Failover to same-region backup node {} ({})",
                                        probed.label, probed.country
                                    ),
                                    created_at: Database::now_iso(),
                                });
                                return Ok(Some(probed.id));
                            }
                        }
                    }
                }
            }
        }

        bail!(
            "primary node {} is DEAD and no same-region backup node passed health check",
            primary.label
        );
    }

    /// Live counters across all active forwarders keyed by listen port.
    pub async fn forwarder_metrics(&self) -> HashMap<u16, (u64, u64, u64, u64, u64)> {
        let map = self.forwarders.lock().await;
        map.iter()
            .map(|(p, h)| (*p, h.snapshot_stats()))
            .collect()
    }
}

fn format_proxy_url(up: &UpstreamTarget) -> String {
    let scheme = match up.scheme {
        ProxyScheme::Http => "http",
        ProxyScheme::Socks5h => "socks5h",
    };
    let host = if up.host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_ipv6())
        && !up.host.starts_with('[')
    {
        format!("[{}]", up.host)
    } else {
        up.host.clone()
    };
    match (&up.username, &up.password) {
        (Some(u), Some(p)) if !u.is_empty() || !p.is_empty() => {
            format!(
                "{scheme}://{}:{}@{host}:{}",
                percent_encode_userinfo(u),
                percent_encode_userinfo(p),
                up.port
            )
        }
        _ => format!("{scheme}://{host}:{}", up.port),
    }
}

fn percent_encode_userinfo(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn extract_ip_from_echo(body: &str) -> Option<String> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(ip) = v.get("ip").and_then(|x| x.as_str()) {
            return Some(ip.trim().to_string());
        }
    }
    let trimmed = body.trim();
    if trimmed.parse::<std::net::IpAddr>().is_ok() {
        return Some(trimmed.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_url_percent_encodes_userinfo_and_brackets_ipv6() {
        let up = UpstreamTarget {
            node_id: "n".into(),
            scheme: ProxyScheme::Http,
            host: "2001:db8::1".into(),
            port: 8080,
            username: Some("user@example".into()),
            password: Some("p@ss/word%".into()),
        };
        let url = format_proxy_url(&up);
        assert_eq!(
            url,
            "http://user%40example:p%40ss%2Fword%25@[2001:db8::1]:8080"
        );
        assert!(reqwest::Proxy::all(&url).is_ok());
    }
}
