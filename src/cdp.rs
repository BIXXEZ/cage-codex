use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::models::ProfileEnvConfig;

/// Check whether a Chromium DevTools endpoint is reachable on `127.0.0.1:<port>`.
pub async fn cdp_up(port: u16) -> bool {
    let client = match reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
    {
        Ok(c) => c,
        Err(_) => return false,
    };
    let url = format!("http://127.0.0.1:{port}/json/version");
    match client.get(&url).send().await {
        Ok(r) => r.status().is_success(),
        Err(_) => false,
    }
}

/// Fetch browser-level WebSocket debugger URL from `/json/version`.
pub async fn browser_ws_url(port: u16) -> Result<String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()?;
    let url = format!("http://127.0.0.1:{port}/json/version");
    let v: Value = client
        .get(&url)
        .send()
        .await
        .context("connect to CDP /json/version")?
        .json()
        .await?;
    v.get("webSocketDebuggerUrl")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .context("CDP /json/version missing webSocketDebuggerUrl")
}

/// List open page targets via `/json/list`.
pub async fn list_pages(port: u16) -> Result<Vec<Value>> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()?;
    let url = format!("http://127.0.0.1:{port}/json/list");
    let list: Vec<Value> = client.get(&url).send().await?.json().await?;
    Ok(list
        .into_iter()
        .filter(|t| t.get("type").and_then(|x| x.as_str()) == Some("page"))
        .collect())
}

/// Open a URL inside a specific Chromium instance via `Target.createTarget` (or `/json/new`).
pub async fn open_url_in_browser(port: u16, target_url: &str) -> Result<String> {
    let ws_url = browser_ws_url(port).await?;
    let res = send_cdp_command(
        &ws_url,
        "Target.createTarget",
        json!({ "url": target_url }),
    )
    .await?;
    Ok(res
        .get("targetId")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string())
}

/// Apply official DevTools regional overrides (`Emulation.setTimezoneOverride`, `setLocaleOverride`)
/// to all open pages in the browser.
pub async fn apply_emulation_to_pages(port: u16, env: &ProfileEnvConfig) -> Result<()> {
    let pages = list_pages(port).await?;
    for page in pages {
        if let Some(ws) = page.get("webSocketDebuggerUrl").and_then(|x| x.as_str()) {
            let _ = apply_emulation_ws(ws, env).await;
        }
    }
    Ok(())
}

async fn apply_emulation_ws(page_ws: &str, env: &ProfileEnvConfig) -> Result<()> {
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(5), connect_async(page_ws))
        .await
        .context("CDP page WS timeout")??;

    let mut id_counter = 1u64;
    let cmds = build_emulation_commands(env);
    for (method, params) in cmds {
        let payload = json!({ "id": id_counter, "method": method, "params": params });
        id_counter += 1;
        ws.send(Message::Text(payload.to_string().into())).await?;
        let _ = wait_for_reply(&mut ws, id_counter - 1).await;
    }
    let _ = ws.close(None).await;
    Ok(())
}

fn build_emulation_commands(env: &ProfileEnvConfig) -> Vec<(&'static str, Value)> {
    let mut cmds = Vec::new();
    if !env.timezone.trim().is_empty() {
        cmds.push((
            "Emulation.setTimezoneOverride",
            json!({ "timezoneId": env.timezone }),
        ));
    }
    if !env.lang.trim().is_empty() {
        cmds.push((
            "Emulation.setLocaleOverride",
            json!({ "locale": env.lang }),
        ));
    }
    let accept_lang = if env.languages.is_empty() {
        env.lang.clone()
    } else {
        env.languages.join(",")
    };
    if !accept_lang.trim().is_empty() {
        cmds.push(("Network.enable", json!({})));
        cmds.push((
            "Network.setExtraHTTPHeaders",
            json!({ "headers": { "Accept-Language": accept_lang } }),
        ));
    }
    if let Some(ref ua) = env.user_agent_override {
        if !ua.trim().is_empty() {
            cmds.push((
                "Emulation.setUserAgentOverride",
                json!({
                    "userAgent": ua,
                    "acceptLanguage": accept_lang,
                    "platform": env.platform_override.as_deref().unwrap_or("Win32")
                }),
            ));
        }
    }
    cmds
}

/// Evaluate an async JS expression in a page target (preferring one matching `url_hint`).
pub async fn evaluate_js_in_page(
    port: u16,
    url_hint: Option<&str>,
    env: Option<&ProfileEnvConfig>,
    expression: &str,
) -> Result<Value> {
    let pages = list_pages(port).await?;
    let page = if let Some(hint) = url_hint {
        pages
            .iter()
            .find(|p| {
                p.get("url")
                    .and_then(|u| u.as_str())
                    .map(|u| u.contains(hint))
                    .unwrap_or(false)
            })
            .or_else(|| pages.first())
    } else {
        pages.first()
    }
    .context("no open Chromium page target found")?;

    let ws_url = page
        .get("webSocketDebuggerUrl")
        .and_then(|x| x.as_str())
        .context("page target missing webSocketDebuggerUrl")?;

    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(6), connect_async(ws_url))
        .await
        .context("CDP page WS connect timeout")??;

    let mut req_id = 1u64;
    if let Some(cfg) = env {
        for (method, params) in build_emulation_commands(cfg) {
            let payload = json!({ "id": req_id, "method": method, "params": params });
            ws.send(Message::Text(payload.to_string().into())).await?;
            let _ = wait_for_reply(&mut ws, req_id).await;
            req_id += 1;
        }
    }

    let eval_payload = json!({
        "id": req_id,
        "method": "Runtime.evaluate",
        "params": {
            "expression": expression,
            "awaitPromise": true,
            "returnByValue": true
        }
    });
    ws.send(Message::Text(eval_payload.to_string().into())).await?;
    let reply = wait_for_reply(&mut ws, req_id).await?;
    let _ = ws.close(None).await;

    if let Some(exc) = reply.pointer("/result/exceptionDetails") {
        bail!("CDP Runtime.evaluate exception: {}", exc);
    }
    Ok(reply
        .pointer("/result/result/value")
        .cloned()
        .unwrap_or(Value::Null))
}

/// Request graceful Chromium shutdown via `Browser.close` so SQLite cookies/history flush to disk.
pub async fn browser_close(port: u16) -> Result<()> {
    let ws_url = browser_ws_url(port).await?;
    let _ = send_cdp_command(&ws_url, "Browser.close", json!({})).await;
    Ok(())
}

async fn send_cdp_command(ws_url: &str, method: &str, params: Value) -> Result<Value> {
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(5), connect_async(ws_url))
        .await
        .context("CDP WS connect timeout")??;
    let payload = json!({ "id": 1, "method": method, "params": params });
    ws.send(Message::Text(payload.to_string().into())).await?;
    let reply = wait_for_reply(&mut ws, 1).await?;
    let _ = ws.close(None).await;
    if let Some(err) = reply.get("error") {
        bail!("CDP {method} error: {err}");
    }
    Ok(reply.get("result").cloned().unwrap_or(Value::Null))
}

async fn wait_for_reply<S>(ws: &mut S, expect_id: u64) -> Result<Value>
where
    S: StreamExt<Item = std::result::Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    tokio::time::timeout(Duration::from_secs(20), async {
        while let Some(msg) = ws.next().await {
            let msg = msg?;
            if let Message::Text(txt) = msg {
                if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                    if v.get("id").and_then(|x| x.as_u64()) == Some(expect_id) {
                        return Ok(v);
                    }
                }
            }
        }
        bail!("CDP WebSocket closed before reply");
    })
    .await
    .context("CDP reply timeout")?
}
