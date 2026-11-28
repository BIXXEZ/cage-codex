use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use url::Url;

use crate::db::Database;

pub const DEFAULT_GITHUB_REPO: &str = "BIXXEZ/cage-codex";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdaterConfig {
    pub github_repo: String,
    pub auto_check: bool,
    pub include_prereleases: bool,
    pub last_checked_at: Option<String>,
    pub last_known_tag: Option<String>,
}

impl Default for UpdaterConfig {
    fn default() -> Self {
        Self {
            github_repo: DEFAULT_GITHUB_REPO.to_string(),
            auto_check: true,
            include_prereleases: false,
            last_checked_at: None,
            last_known_tag: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateUpdaterConfigRequest {
    pub github_repo: Option<String>,
    pub auto_check: Option<bool>,
    pub include_prereleases: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateReleaseInfo {
    pub tag_name: String,
    pub version: String,
    pub name: String,
    pub body: String,
    pub published_at: String,
    pub html_url: String,
    pub prerelease: bool,
    pub recommended_asset: Option<ReleaseAssetInfo>,
    pub assets: Vec<ReleaseAssetInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateStatusSnapshot {
    pub current_version: String,
    pub state: String,
    pub update_available: bool,
    pub config: UpdaterConfig,
    pub latest_release: Option<UpdateReleaseInfo>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub progress_pct: Option<f64>,
    pub sha256_verified: bool,
    pub local_installer_path: Option<String>,
    pub message: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct UpdaterManager {
    db: Database,
    client: reqwest::Client,
    state: Arc<Mutex<UpdateStatusSnapshot>>,
    installing_guard: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

impl UpdaterManager {
    pub fn new(db: Database) -> Self {
        let cfg = Self::load_config(&db);
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .user_agent(format!("CAGE-CODEX/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("updater reqwest client");
        let snapshot = UpdateStatusSnapshot {
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            state: "idle".to_string(),
            update_available: false,
            config: cfg,
            latest_release: None,
            downloaded_bytes: 0,
            total_bytes: None,
            progress_pct: None,
            sha256_verified: false,
            local_installer_path: None,
            message: None,
            error: None,
        };
        Self {
            db,
            client,
            state: Arc::new(Mutex::new(snapshot)),
            installing_guard: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    pub fn current_version() -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    fn load_config(db: &Database) -> UpdaterConfig {
        match db.get_updater_settings_json() {
            Ok(Some(raw)) => serde_json::from_str(&raw).unwrap_or_default(),
            _ => UpdaterConfig::default(),
        }
    }

    fn persist_config(&self, cfg: &UpdaterConfig) -> Result<()> {
        let raw = serde_json::to_string(cfg)?;
        self.db.save_updater_settings_json(&raw)
    }

    pub fn status(&self) -> UpdateStatusSnapshot {
        self.state.lock().expect("updater lock").clone()
    }

    pub fn update_config(&self, req: UpdateUpdaterConfigRequest) -> Result<UpdaterConfig> {
        let mut snap = self.state.lock().expect("updater lock");
        let mut cfg = snap.config.clone();
        if let Some(repo) = req.github_repo {
            cfg.github_repo = validate_github_repo(&repo)?;
        }
        if let Some(auto) = req.auto_check {
            cfg.auto_check = auto;
        }
        if let Some(pre) = req.include_prereleases {
            cfg.include_prereleases = pre;
        }
        self.persist_config(&cfg)?;
        snap.config = cfg.clone();
        Ok(cfg)
    }

    pub async fn check_for_updates(&self) -> Result<UpdateStatusSnapshot> {
        let cfg = {
            let mut snap = self.state.lock().expect("updater lock");
            snap.state = "checking".to_string();
            snap.error = None;
            snap.message = Some("Checking GitHub Releases...".to_string());
            snap.config.clone()
        };

        let repo = validate_github_repo(&cfg.github_repo)?;
        let api_url = if cfg.include_prereleases {
            format!("https://api.github.com/repos/{repo}/releases?per_page=10")
        } else {
            format!("https://api.github.com/repos/{repo}/releases/latest")
        };

        let resp = match self
            .client
            .get(&api_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                return Err(self.set_error(format!("GitHub API request failed: {e}")));
            }
        };

        if resp.status().as_u16() == 404 {
            let mut snap = self.state.lock().expect("updater lock");
            snap.state = "up_to_date".to_string();
            snap.update_available = false;
            snap.latest_release = None;
            snap.error = None;
            snap.config.last_checked_at = Some(Database::now_iso());
            let _ = self.persist_config(&snap.config);
            snap.message = Some("No published GitHub releases yet".to_string());
            return Ok(snap.clone());
        }

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(self.set_error(format!(
                "GitHub API HTTP {}: {}",
                status.as_u16(),
                text.chars().take(200).collect::<String>()
            )));
        }

        let release: GhRelease = if cfg.include_prereleases {
            let list: Vec<GhRelease> = resp
                .json()
                .await
                .map_err(|e| self.set_error(format!("Invalid GitHub releases payload: {e}")))?;
            match list.into_iter().find(|r| !r.draft) {
                Some(r) => r,
                None => {
                    let mut snap = self.state.lock().expect("updater lock");
                    snap.state = "up_to_date".to_string();
                    snap.update_available = false;
                    snap.latest_release = None;
                    snap.config.last_checked_at = Some(Database::now_iso());
                    let _ = self.persist_config(&snap.config);
                    snap.message = Some("No published GitHub releases yet".to_string());
                    return Ok(snap.clone());
                }
            }
        } else {
            resp.json()
                .await
                .map_err(|e| self.set_error(format!("Invalid GitHub release payload: {e}")))?
        };

        let mut checksum_map = std::collections::HashMap::<String, String>::new();
        for asset in &release.assets {
            let lower = asset.name.to_ascii_lowercase();
            if (lower == "sha256sums.txt" || lower.ends_with(".sha256"))
                && asset.size > 0
                && asset.size <= 128 * 1024
                && is_allowed_release_download_url(&asset.browser_download_url)
            {
                if let Ok(r) = self.client.get(&asset.browser_download_url).send().await {
                    if r.status().is_success() {
                        if let Ok(txt) = r.text().await {
                            parse_sha256_manifest(&txt, &mut checksum_map);
                        }
                    }
                }
            }
        }

        let assets: Vec<ReleaseAssetInfo> = release
            .assets
            .iter()
            .filter(|a| is_allowed_release_download_url(&a.browser_download_url))
            .map(|a| {
                let api_digest = a
                    .digest
                    .as_deref()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .map(|s| s.trim().to_ascii_lowercase());
                let manifest_digest = checksum_map.get(&a.name).cloned();
                ReleaseAssetInfo {
                    name: a.name.clone(),
                    download_url: a.browser_download_url.clone(),
                    size: a.size,
                    sha256: api_digest.or(manifest_digest),
                }
            })
            .collect();

        let recommended_asset = pick_windows_asset(&assets);
        let latest_ver = normalize_version(&release.tag_name);
        let current_ver = Self::current_version();
        let has_newer = is_newer_version(&latest_ver, current_ver);

        let info = UpdateReleaseInfo {
            tag_name: release.tag_name.clone(),
            version: latest_ver.clone(),
            name: release
                .name
                .unwrap_or_else(|| release.tag_name.clone()),
            body: release.body.unwrap_or_default(),
            published_at: release.published_at.unwrap_or_default(),
            html_url: release.html_url,
            prerelease: release.prerelease,
            recommended_asset,
            assets,
        };

        let mut snap = self.state.lock().expect("updater lock");
        snap.config.last_checked_at = Some(Database::now_iso());
        snap.config.last_known_tag = Some(info.tag_name.clone());
        let _ = self.persist_config(&snap.config);
        snap.latest_release = Some(info.clone());
        snap.update_available = has_newer;
        snap.error = None;
        snap.state = if has_newer {
            snap.message = Some(format!("Patch {} available", info.tag_name));
            "available".to_string()
        } else {
            snap.message = Some(format!("Up to date (v{})", current_ver));
            "up_to_date".to_string()
        };
        Ok(snap.clone())
    }

    pub async fn download_and_install(
        &self,
        exit_callback: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<UpdateStatusSnapshot> {
        let _lock = self
            .installing_guard
            .try_lock()
            .map_err(|_| anyhow!("Update download/install already in progress"))?;

        let current_snap = self.check_for_updates().await?;
        if !current_snap.update_available {
            bail!(
                "Already running latest version v{}",
                current_snap.current_version
            );
        }
        let release = current_snap
            .latest_release
            .clone()
            .ok_or_else(|| anyhow!("No release metadata available"))?;
        let asset = release
            .recommended_asset
            .clone()
            .ok_or_else(|| anyhow!("No Windows installer or binary asset found in release"))?;

        if !is_allowed_release_download_url(&asset.download_url) {
            bail!("Blocked untrusted download host: {}", asset.download_url);
        }

        let safe_tag: String = release
            .tag_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
            .collect();
        let safe_name: String = Path::new(&asset.name)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow!("Invalid asset filename"))?
            .to_string();

        let update_dir = std::env::temp_dir()
            .join("cage-codex-updates")
            .join(&safe_tag);
        tokio::fs::create_dir_all(&update_dir).await?;
        let dest_path = update_dir.join(&safe_name);

        {
            let mut snap = self.state.lock().expect("updater lock");
            snap.state = "downloading".to_string();
            snap.downloaded_bytes = 0;
            snap.total_bytes = Some(asset.size);
            snap.progress_pct = Some(0.0);
            snap.sha256_verified = false;
            snap.error = None;
            snap.message = Some(format!("Downloading {}...", safe_name));
        }

        let resp = match self.client.get(&asset.download_url).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                return Err(self.set_error(format!(
                    "Asset download failed with HTTP {}",
                    r.status().as_u16()
                )));
            }
            Err(e) => {
                return Err(self.set_error(format!("Asset download failed: {e}")));
            }
        };

        let total = resp.content_length().or(Some(asset.size));
        {
            let mut snap = self.state.lock().expect("updater lock");
            snap.total_bytes = total;
        }

        let mut file = tokio::fs::File::create(&dest_path).await?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut stream = resp.bytes_stream();
        while let Some(chunk_res) = stream.next().await {
            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    let _ = tokio::fs::remove_file(&dest_path).await;
                    return Err(self.set_error(format!("Download interrupted: {e}")));
                }
            };
            file.write_all(&chunk).await?;
            hasher.update(&chunk);
            downloaded += chunk.len() as u64;

            let mut snap = self.state.lock().expect("updater lock");
            snap.downloaded_bytes = downloaded;
            snap.progress_pct = total.filter(|&t| t > 0).map(|t| {
                ((downloaded as f64 / t as f64) * 100.0).min(100.0)
            });
        }
        file.flush().await?;
        drop(file);

        if downloaded < 64 * 1024 {
            let _ = tokio::fs::remove_file(&dest_path).await;
            return Err(self.set_error(
                "Downloaded patch is unexpectedly small (< 64 KB)".to_string(),
            ));
        }

        let actual_sha256 = hex::encode(hasher.finalize());
        let verified = match asset.sha256.as_deref() {
            Some(expected) => {
                if !actual_sha256.eq_ignore_ascii_case(expected.trim()) {
                    let _ = tokio::fs::remove_file(&dest_path).await;
                    return Err(self.set_error(format!(
                        "SHA-256 verification failed (expected {expected}, got {actual_sha256})"
                    )));
                }
                true
            }
            None => false,
        };

        let current_exe = std::env::current_exe().context("resolve current executable path")?;
        spawn_patch_helper(&update_dir, &dest_path, &current_exe, std::process::id())
            .map_err(|e| self.set_error(format!("Failed to launch installer: {e}")))?;

        let result_snap = {
            let mut snap = self.state.lock().expect("updater lock");
            snap.state = "installing".to_string();
            snap.progress_pct = Some(100.0);
            snap.sha256_verified = verified;
            snap.local_installer_path = Some(dest_path.to_string_lossy().to_string());
            snap.message = Some(format!(
                "Applying patch {} and restarting...",
                release.tag_name
            ));
            snap.clone()
        };

        tracing::info!(
            "Scheduled patch installer {} (sha256_verified={}) for PID {}",
            dest_path.display(),
            verified,
            std::process::id()
        );

        if let Some(cb) = exit_callback {
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(450)).await;
                cb();
            });
        } else {
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(450)).await;
                std::process::exit(0);
            });
        }

        Ok(result_snap)
    }

    fn set_error(&self, err_msg: String) -> anyhow::Error {
        let mut snap = self.state.lock().expect("updater lock");
        snap.state = "error".to_string();
        snap.error = Some(err_msg.clone());
        snap.message = Some(err_msg.clone());
        anyhow!(err_msg)
    }
}

pub fn validate_github_repo(raw: &str) -> Result<String> {
    let trimmed = raw.trim().trim_matches('/');
    let trimmed = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .unwrap_or(trimmed);
    let trimmed = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() != 2 {
        bail!("GitHub repository must be in 'owner/repo' format");
    }
    for part in &parts {
        if part.is_empty()
            || part.contains("..")
            || !part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            bail!("Invalid characters in GitHub repository name");
        }
    }
    Ok(format!("{}/{}", parts[0], parts[1]))
}

pub fn is_allowed_release_download_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    matches!(
        parsed.host_str(),
        Some(
            "github.com"
                | "api.github.com"
                | "objects.githubusercontent.com"
                | "release-assets.githubusercontent.com"
                | "github-releases.githubusercontent.com"
        )
    )
}

pub fn normalize_version(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_string()
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> ((u64, u64, u64), Option<String>) {
        let clean = normalize_version(s);
        let (core, pre) = match clean.split_once('-') {
            Some((c, p)) => (c, Some(p.to_string())),
            None => (clean.as_str(), None),
        };
        let mut nums = core.split('.').map(|x| x.parse::<u64>().unwrap_or(0));
        (
            (
                nums.next().unwrap_or(0),
                nums.next().unwrap_or(0),
                nums.next().unwrap_or(0),
            ),
            pre,
        )
    };
    let (l_num, l_pre) = parse(latest);
    let (c_num, c_pre) = parse(current);
    if l_num != c_num {
        return l_num > c_num;
    }
    match (l_pre, c_pre) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(lp), Some(cp)) => lp > cp,
        (None, None) => false,
    }
}

fn pick_windows_asset(assets: &[ReleaseAssetInfo]) -> Option<ReleaseAssetInfo> {
    let valid: Vec<&ReleaseAssetInfo> = assets
        .iter()
        .filter(|a| {
            let l = a.name.to_ascii_lowercase();
            !l.ends_with(".sha256") && !l.ends_with(".sig") && !l.ends_with(".txt")
        })
        .collect();

    if let Some(a) = valid
        .iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
    {
        return Some((*a).clone());
    }
    if let Some(a) = valid
        .iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
    {
        return Some((*a).clone());
    }
    if let Some(a) = valid.iter().find(|a| {
        let l = a.name.to_ascii_lowercase();
        l.ends_with(".exe") && !l.contains("cli")
    }) {
        return Some((*a).clone());
    }
    valid
        .iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        .map(|a| (*a).clone())
}

fn parse_sha256_manifest(txt: &str, out: &mut std::collections::HashMap<String, String>) {
    for line in txt.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(fname) = parts.next() else {
            continue;
        };
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            let base = fname.trim_start_matches('*');
            let base = Path::new(base)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(base);
            out.insert(base.to_string(), hash.to_ascii_lowercase());
        }
    }
}

#[cfg(windows)]
fn spawn_patch_helper(
    update_dir: &Path,
    installer_path: &Path,
    current_exe: &Path,
    pid: u32,
) -> Result<()> {
    use std::os::windows::process::CommandExt;

    let script_path = update_dir.join("apply_patch.ps1");
    let lower_name = installer_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    let script = if lower_name.ends_with("-setup.exe") || lower_name.contains("setup") {
        format!(
            r#"param([int]$TargetPid, [string]$Installer, [string]$CurrentExe)
for ($i = 0; $i -lt 45; $i++) {{
    if (-not (Get-Process -Id $TargetPid -ErrorAction SilentlyContinue)) {{ break }}
    Start-Sleep -Milliseconds 500
}}
Start-Process -FilePath $Installer -ArgumentList "/S" -Wait
$candidates = @(
    $CurrentExe,
    (Join-Path $env:LOCALAPPDATA "CAGE CODEX\CAGE CODEX.exe"),
    (Join-Path $env:LOCALAPPDATA "CAGE CODEX\cage-codex-desktop.exe"),
    (Join-Path $env:LOCALAPPDATA "Programs\CAGE CODEX\CAGE CODEX.exe")
) | Where-Object {{ $_ -and (Test-Path $_) }}
$launch = $candidates | Select-Object -First 1
if ($launch) {{
    Start-Process -FilePath $launch
}}
"#,
        )
    } else if lower_name.ends_with(".msi") {
        format!(
            r#"param([int]$TargetPid, [string]$Installer, [string]$CurrentExe)
for ($i = 0; $i -lt 45; $i++) {{
    if (-not (Get-Process -Id $TargetPid -ErrorAction SilentlyContinue)) {{ break }}
    Start-Sleep -Milliseconds 500
}}
Start-Process -FilePath "msiexec.exe" -ArgumentList @("/i", "`"$Installer`"", "/passive") -Wait
if (Test-Path $CurrentExe) {{
    Start-Process -FilePath $CurrentExe
}}
"#,
        )
    } else {
        r#"param([int]$TargetPid, [string]$Installer, [string]$CurrentExe)
for ($i = 0; $i -lt 45; $i++) {
    if (-not (Get-Process -Id $TargetPid -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 500
}
Copy-Item -Path $Installer -Destination $CurrentExe -Force
Start-Process -FilePath $CurrentExe
"#
        .to_string()
    };

    std::fs::write(&script_path, script)?;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script_path)
        .arg("-TargetPid")
        .arg(pid.to_string())
        .arg("-Installer")
        .arg(installer_path)
        .arg("-CurrentExe")
        .arg(current_exe)
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .context("spawn apply_patch.ps1")?;

    Ok(())
}

#[cfg(not(windows))]
fn spawn_patch_helper(
    _update_dir: &Path,
    installer_path: &Path,
    _current_exe: &Path,
    _pid: u32,
) -> Result<()> {
    bail!(
        "Automatic installer launch is only supported on Windows; patch downloaded to {}",
        installer_path.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison_and_repo_validation() {
        assert!(is_newer_version("v0.1.1", "0.1.0"));
        assert!(is_newer_version("0.2.0", "0.1.9"));
        assert!(is_newer_version("0.1.0", "0.1.0-beta.1"));
        assert!(!is_newer_version("v0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.0.9", "0.1.0"));

        assert_eq!(
            validate_github_repo("https://github.com/BIXXEZ/cage-codex.git").unwrap(),
            "BIXXEZ/cage-codex"
        );
        assert_eq!(
            validate_github_repo("BIXXEZ/cage-codex").unwrap(),
            "BIXXEZ/cage-codex"
        );
        assert!(validate_github_repo("https://evil.com/x").is_err());
        assert!(validate_github_repo("../etc/passwd").is_err());
        assert!(is_allowed_release_download_url(
            "https://github.com/BIXXEZ/cage-codex/releases/download/v0.1.0/setup.exe"
        ));
        assert!(!is_allowed_release_download_url(
            "http://github.com/BIXXEZ/cage-codex/releases/download/v0.1.0/setup.exe"
        ));
        assert!(!is_allowed_release_download_url(
            "https://evil.example/setup.exe"
        ));
    }
}
