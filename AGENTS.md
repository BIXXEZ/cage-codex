# AGENTS.md — Contributor & AI Coding Agent Guide (`CAGE CODEX`)

Welcome! This repository (`BIXXEZ/cage-codex`) is open to **Pull Requests** and **GitHub Issues** from human contributors and autonomous coding agents.

The author's personal feature requirements are already satisfied by the current release, **so community & agent Pull Requests are the primary way new integrations and fixes land** — every well-tested PR will be reviewed and merged into `main`. If you discover a bug, blocker, or compatibility issue while using or extending the app, **please open an Issue** (`https://github.com/BIXXEZ/cage-codex/issues`) or submit a **PR**.

---

## Core Purpose & Invariants (Do Not Break)

`CAGE CODEX` solves 3 pain points of running multiple Codex / OpenAI accounts on one PC compared to standard single-context `cockpit`:
1. **Quota exhaustion**: Pools multiple accounts behind one loopback OpenAI/Responses gateway (`127.0.0.1:17420/v1`) with quota-aware scheduling and cooldown recovery.
2. **Account ban / flag risk**: Keeps each account in an isolated Chromium **cage** (`--user-data-dir`, isolated cookies, `device_id`, `CODEX_HOME`).
3. **Geo / onboarding friction**: Pairs each cage with its own proxy node (`HTTP/CONNECT` or `SOCKS5h`), matching timezone/locale defaults, and fail-closed WebRTC/DNS leak checks.

### Strict Security & Isolation Invariants
- **Loopback only**: Never bind Gateway (`17420`), forwarders (`18500–18900`), CDP (`9600–9900`), or OAuth callback (`1455`) to `0.0.0.0` or external interfaces.
- **Strict fail-closed**: When a cage has `strict_fail_closed = true`, proxy failures MUST NOT fall back to direct host traffic (`src/proxy_fwd.rs`, `src/profile_manager.rs`).
- **Secrets protection**: Credentials stay encrypted inside `vault.master.dpapi` + SQLite (`src/vault.rs`) and must never be committed or logged in plaintext (`src/redact.rs`).
- **Self-contained binary**: Always keep `frontend/dist` embedded cleanly at build time via `build.rs` and avoid hardcoding machine-specific paths when `J:\` does not exist (`src/config.rs`).

---

## High-Value Extension Ideas (PRs Welcome!)

Agents and contributors looking to extend CAGE CODEX can easily plug in new VPN / tunnel integrations:

### Adding **Happ** or External VPN Clients (`Sing-box`, `Hiddify`, `v2rayN`, `Clash / Mihomo`, `WireGuard`, etc.)
The proxy subsystem is intentionally decoupled so adding Happ or similar VPN programs is straightforward:
1. **`src/models.rs` & `src/node_manager.rs`**:
   - Extend `ProxyScheme` / node import parsers (`import-text` / `import-json`) to accept Happ subscription/share links (`vless://`, `vmess://`, `trojan://`, `ss://`, `happ://`) or detect local VPN client SOCKS5/HTTP listeners.
2. **`src/proxy_fwd.rs`**:
   - Route per-cage local forwarders (`127.0.0.1:<local_fwd_port>`) into an external VPN client's local proxy port or spawn/supervise lightweight sidecar tunnels per cage with process lifecycle cleanup in `CageEngine::shutdown_all` (`src/lib.rs`).
3. **`src/control_api.rs` & `frontend/src/pages/NodesPage.tsx`**:
   - Expose clean import / Happ-detect buttons in the **Connection (`Nodes`)** UI with bilingual (`RU` + `EN`) labels in `frontend/src/i18n/translations.ts`.

Other welcome PR areas:
- Additional AI CLI / provider presets (`GatewayPage.tsx`, `src/gateway.rs`)
- macOS / Linux packaging targets alongside Windows NSIS (`src-tauri/tauri.conf.json`, `.github/workflows/release.yml`)
- Custom visual themes and mascot packs (`src/themes.rs`)

---

## Required Checks Before Opening a Pull Request

Run all checks cleanly from the repository root before submitting a PR:

```powershell
# 1. Frontend TypeScript + Vite production build (must run so build.rs embeds fresh assets)
cd frontend
npm ci
npm run build
cd ..

# 2. Full Rust unit & integration test suite
cargo test --workspace

# 3. Release compilation check
cargo build --release --workspace
```

Also verify:
- No runtime databases (`*.sqlite*`, `*.dpapi`), tokens (`auth.json`), or personal proxy lists are tracked (`git status`).
- Any UI changes update **both** Russian (`RU`) and English (`EN`) translations in `frontend/src/i18n/translations.ts`.
- Bug reports or unresolved edge cases are documented cleanly in **GitHub Issues**.
