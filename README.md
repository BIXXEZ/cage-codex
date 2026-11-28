# CAGE CODEX

Standalone desktop orchestrator and local AI API Gateway for isolated Chromium browser profiles, per-profile proxy forwarders, network diagnostics, Codex OAuth/API key authorization, and multi-account quota routing.

Zero external runtime dependencies: bundled SQLite (`rusqlite`), Windows DPAPI + AES-256-GCM Vault, in-process HTTP/CONNECT & SOCKS5h forwarders, embedded React UI, and built-in GitHub Releases patch updater.

## Installation (Windows)

1. Download the latest `CAGE CODEX_*_x64-setup.exe` installer from [GitHub Releases](https://github.com/BIXXEZ/cage-codex/releases).
2. Run the setup wizard (supports Russian and English, per-user install without requiring UAC admin rights).
3. Future patches can be checked, verified (`SHA-256`), downloaded, and installed directly inside **Settings -> GitHub Releases & Auto-Updater**.

## Subsystems

1. **Profile Manager** (`src/profile_manager.rs`): isolated `--user-data-dir` per cage (`%LOCALAPPDATA%\CAGE CODEX\data\profiles` or `J:\cage-codex\profiles` when `J:\` is present), real Chromium engine (`chrome.exe` / `msedge.exe`), capped disk/media caches, and safe cache hygiene (`<= 2 GB` budget across 10 profiles).
2. **Network Diagnostics** (`src/diagnostics.rs`, `GET /diag/{cage_id}`): live CDP checks for Exit IP match, WebRTC ICE leaks (`--force-webrtc-ip-handling-policy=disable_non_proxied_udp`), DNS routing, timezone/language parity, and latency.
3. **Session Manager** (`src/session_manager.rs`): opens isolated login tabs inside the cage browser, tracks session states (`UNKNOWN`, `LOGIN_REQUIRED`, `ACTIVE`, `ACTION_REQUIRED`, `EXPIRED`), timers, and live events.
4. **Codex Authorization** (`src/codex_auth.rs`, `src/vault.rs`): OAuth PKCE onboarding (both inside a caged Chromium and direct browser mode), official API key support, single-flight token refresh, and DPAPI + AES-256-GCM encrypted token vault.
5. **CAGE API Gateway** (`src/gateway.rs`): loopback `127.0.0.1:17420/v1/{models,responses,chat/completions}` with SSE pass-through/translation, Bearer ACL, per-cage proxy pinning, retries, and token/cost telemetry.
6. **Resource Scheduler** (`src/scheduler.rs`): FSM (`READY`, `ACTIVE`, `RATE_LIMITED`, `COOLDOWN`, `AUTH_REQUIRED`, `OFFLINE`, `ERROR`), session affinity, bounded queue, and header/API quota tracking.
7. **Node Manager** (`src/node_manager.rs`, `src/proxy_fwd.rs`): built-in HTTP/CONNECT + SOCKS5h forwarders with fail-closed isolation and health probing.
8. **Desktop Shell & GitHub Updater** (`src-tauri/src/main.rs`, `src/updater.rs`, `src/control_api.rs`): Tauri 2 desktop wrapper with single-instance focus recovery, embedded React frontend (`build.rs`), and GitHub Releases patch downloader/installer.

## Build from Source

Prerequisites: Rust stable toolchain, Node.js 20+, and (for Windows installer packaging) NSIS + `@tauri-apps/cli`.

```powershell
# 1. Build frontend assets (embedded into Rust binary at compile time)
cd frontend
npm ci
npm run build
cd ..

# 2. Run all tests
cargo test --workspace

# 3. Build standalone desktop + CLI release binaries
cargo build --release --workspace

# 4. Build Windows NSIS setup installer (target\release\bundle\nsis\*.exe)
.\frontend\node_modules\.bin\tauri.cmd build --bundles nsis
```

### Headless CLI Usage

```powershell
# Start daemon on 127.0.0.1:17420
.\target\release\cage-codex.exe serve

# Optional: import proxy nodes JSON
.\target\release\cage-codex.exe import-nodes .\nodes.json

# Check storage footprint vs 2 GB budget
.\target\release\cage-codex.exe storage
```
