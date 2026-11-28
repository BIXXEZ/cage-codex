use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

use cage_codex::CageEngine;
use cage_codex::config::AppConfig;
use cage_codex::control_api::{build_router, region_defaults};
use cage_codex::models::{CreateNodeRequest, ProxyScheme};

#[derive(Parser, Debug)]
#[command(name = "cage-codex", version, about = "Standalone CAGE CODEX backend orchestrator")]
struct Cli {
    /// Override data directory (profiles, SQLite DB, DPAPI Vault)
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,

    /// Override listen port (default: 17420)
    #[arg(long, global = true)]
    port: Option<u16>,

    /// Override Chromium/Chrome executable path
    #[arg(long, global = true)]
    browser_bin: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Run the standalone daemon (Control API, Gateway, Proxy Forwarders, Dashboard)
    Serve,
    /// Import proxy nodes from a nodes JSON file (e.g. nodes-full.json)
    ImportNodes {
        /// Path to JSON file containing `{"nodes": [...]}`
        path: PathBuf,
    },
    /// Show disk storage footprint across engine and all profiles vs 2 GB budget
    Storage,
    /// Print status of profiles, nodes, and Codex bindings from local database
    Status,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let mut cfg = AppConfig::default();
    if let Some(d) = cli.data_dir {
        cfg.data_dir = d;
    }
    if let Some(p) = cli.port {
        cfg.listen_port = p;
    }
    if let Some(b) = cli.browser_bin {
        cfg.browser_bin = Some(b);
    }

    let engine = CageEngine::open(cfg.clone())?;

    match cli.command.unwrap_or(Commands::Serve) {
        Commands::Serve => {
            let master_key = engine.gateway.ensure_default_client_key()?;
            let key_preview: String = master_key.chars().take(12).collect();
            engine.spawn_background_loops();

            let addr: SocketAddr = format!("{}:{}", cfg.bind_host, cfg.listen_port)
                .parse()
                .context("invalid bind address")?;
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .with_context(|| format!("bind CAGE CODEX server on {addr}"))?;

            tracing::info!(
                "CAGE CODEX standalone backend listening on http://{addr} (data_dir={}, browser={:?}, gateway_key={}...)",
                cfg.data_dir.display(),
                cfg.browser_bin,
                key_preview
            );
            println!("CAGE CODEX running at http://{addr}");
            println!("  Dashboard UI : http://{addr}/");
            println!("  API Gateway  : http://{addr}/v1");
            println!("  Data Dir     : {}", cfg.data_dir.display());

            let router = build_router(engine.clone());
            let eng_shutdown = engine.clone();
            axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = tokio::signal::ctrl_c().await;
                    tracing::info!("Shutting down CAGE CODEX gracefully...");
                    eng_shutdown.shutdown_all().await;
                })
                .await?;
        }
        Commands::ImportNodes { path } => {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("read {}", path.display()))?;
            let v: serde_json::Value = serde_json::from_str(&text)?;
            let arr = v
                .get("nodes")
                .and_then(|x| x.as_array())
                .or_else(|| v.as_array())
                .context("expected JSON array or {\"nodes\": [...]}")?;
            let mut count = 0usize;
            for item in arr {
                let Some(label) = item.get("label").and_then(|x| x.as_str()) else {
                    continue;
                };
                let Some(host) = item.get("host").and_then(|x| x.as_str()) else {
                    continue;
                };
                let Some(port) = item.get("port").and_then(|x| x.as_u64()) else {
                    continue;
                };
                let scheme_s = item.get("scheme").and_then(|x| x.as_str()).unwrap_or("http");
                let Some(scheme) = ProxyScheme::parse(scheme_s) else {
                    continue;
                };
                let cc = item
                    .get("countryCode")
                    .and_then(|x| x.as_str())
                    .unwrap_or("US");
                let (tz, lang) = region_defaults(cc);
                let req = CreateNodeRequest {
                    label: label.to_string(),
                    scheme,
                    host: host.to_string(),
                    port: port as u16,
                    username: item.get("user").and_then(|x| x.as_str()).map(ToString::to_string),
                    password: item.get("pass").and_then(|x| x.as_str()).map(ToString::to_string),
                    country: cc.to_string(),
                    city: item
                        .get("city")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    timezone_expected: tz.to_string(),
                    lang_expected: lang.to_string(),
                    tier: item
                        .get("tier")
                        .and_then(|x| x.as_str())
                        .unwrap_or("A")
                        .to_string(),
                    is_dedicated: true,
                };
                if engine.nodes.create_node(req).is_ok() {
                    count += 1;
                }
            }
            println!("Imported {count} nodes into DPAPI Vault + SQLite.");
        }
        Commands::Storage => {
            let s = engine.profiles.storage_summary()?;
            println!("{}", serde_json::to_string_pretty(&s)?);
        }
        Commands::Status => {
            let profiles = engine.profiles.list_profiles()?;
            let nodes = engine.nodes.list_nodes()?;
            let bindings = engine.db.list_bindings()?;
            let sched = engine.scheduler.status()?;
            println!(
                "Profiles: {} | Nodes: {} | Bindings: {} (READY={}, Q={})",
                profiles.len(),
                nodes.len(),
                bindings.len(),
                sched.ready_count,
                sched.queued_requests
            );
            for p in profiles {
                println!(
                    "  [{}] {} ({}) cdp={} fwd={} node={:?} disk={}KB",
                    p.runtime_status.as_str(),
                    p.display_name,
                    p.slug,
                    p.cdp_port,
                    p.local_fwd_port,
                    p.active_node_id,
                    p.disk_bytes / 1024
                );
            }
        }
    }

    Ok(())
}
