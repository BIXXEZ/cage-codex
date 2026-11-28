#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{Context, Result};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tracing_subscriber::EnvFilter;
use url::Url;

use cage_codex::config::AppConfig;
use cage_codex::control_api::build_router;
use cage_codex::CageEngine;

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn try_focus_existing_window() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, SW_RESTORE,
        SW_SHOW,
    };
    let title = to_wide_null("CAGE CODEX");
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 {
            return false;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
    }
    true
}

#[cfg(not(windows))]
fn try_focus_existing_window() -> bool {
    false
}

#[cfg(windows)]
fn show_error_dialog(title: &str, message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let t = to_wide_null(title);
    let m = to_wide_null(message);
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            m.as_ptr(),
            t.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn show_error_dialog(_title: &str, _message: &str) {}

fn probe_existing_backend(host: &str, port: u16) -> Option<SocketAddr> {
    let connect_host = if host == "0.0.0.0" || host.is_empty() {
        "127.0.0.1"
    } else {
        host
    };
    let addr: SocketAddr = format!("{connect_host}:{port}").parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
    let req = format!(
        "GET /health HTTP/1.0\r\nHost: {connect_host}:{port}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = [0u8; 1024];
    let n = stream.read(&mut buf).ok()?;
    let resp = String::from_utf8_lossy(&buf[..n]);
    if resp.contains("200 OK") && resp.contains("cage-codex") {
        Some(addr)
    } else {
        None
    }
}

fn build_main_window(
    app: &tauri::App,
    label: &str,
    url: &Url,
    data_dir: Option<PathBuf>,
) -> tauri::Result<WebviewWindow> {
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url.clone()))
        .title("CAGE CODEX")
        .inner_size(1380.0, 880.0)
        .min_inner_size(1060.0, 680.0)
        .resizable(true)
        .focused(true)
        .disable_drag_drop_handler();
    if let Some(dir) = data_dir {
        builder = builder.data_directory(dir);
    }
    builder.build()
}

fn start_embedded_backend(cfg: AppConfig) -> Result<(SocketAddr, CageEngine, tokio::sync::oneshot::Sender<()>, std::thread::JoinHandle<()>)> {
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(SocketAddr, CageEngine)>>();
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();

    let handle = std::thread::Builder::new()
        .name("cage-codex-backend".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(err) => {
                    let _ = ready_tx.send(Err(err.into()));
                    return;
                }
            };

            rt.block_on(async move {
                let engine = match CageEngine::open(cfg.clone()) {
                    Ok(eng) => eng,
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };
                if let Err(err) = engine.gateway.ensure_default_client_key() {
                    let _ = ready_tx.send(Err(err));
                    return;
                }
                engine.spawn_background_loops();

                let preferred: SocketAddr = format!("{}:{}", cfg.bind_host, cfg.listen_port)
                    .parse()
                    .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 17420)));
                let listener = match tokio::net::TcpListener::bind(preferred).await {
                    Ok(l) => l,
                    Err(_) => {
                        let fallback = SocketAddr::from(([127, 0, 0, 1], 0));
                        match tokio::net::TcpListener::bind(fallback).await {
                            Ok(l) => l,
                            Err(err) => {
                                let _ = ready_tx.send(Err(err.into()));
                                return;
                            }
                        }
                    }
                };

                let bound_addr = match listener.local_addr() {
                    Ok(a) => a,
                    Err(err) => {
                        let _ = ready_tx.send(Err(err.into()));
                        return;
                    }
                };

                tracing::info!("CAGE CODEX Desktop backend bound to http://{bound_addr}");
                let _ = ready_tx.send(Ok((bound_addr, engine.clone())));

                let router = build_router(engine.clone());
                let eng_shutdown = engine.clone();
                let _ = axum::serve(listener, router)
                    .with_graceful_shutdown(async move {
                        let _ = shutdown_rx.await;
                        eng_shutdown.shutdown_all().await;
                    })
                    .await;
            });
        })
        .context("spawn backend thread")?;

    let (addr, engine) = ready_rx
        .recv()
        .context("receive backend startup status")??;
    Ok((addr, engine, shutdown_tx, handle))
}

fn main() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .try_init();

    let cfg = AppConfig::default();
    let app_handle_slot: Arc<Mutex<Option<tauri::AppHandle>>> = Arc::new(Mutex::new(None));
    let (addr, shutdown_slot, thread_slot) =
        if let Some(existing_addr) = probe_existing_backend(&cfg.bind_host, cfg.listen_port) {
            if try_focus_existing_window() {
                tracing::info!("Existing CAGE CODEX window found and focused.");
                return;
            }
            tracing::info!("Attaching UI shell to running backend at http://{existing_addr}");
            (
                existing_addr,
                Arc::new(Mutex::new(None)),
                Arc::new(Mutex::new(None)),
            )
        } else {
            match start_embedded_backend(cfg) {
                Ok((addr, engine, shutdown_tx, backend_thread)) => {
                    let slot = app_handle_slot.clone();
                    engine.set_exit_handler(Arc::new(move || {
                        if let Ok(guard) = slot.lock() {
                            if let Some(handle) = guard.as_ref() {
                                handle.exit(0);
                            }
                        }
                    }));
                    (
                        addr,
                        Arc::new(Mutex::new(Some(shutdown_tx))),
                        Arc::new(Mutex::new(Some(backend_thread))),
                    )
                }
                Err(err) => {
                    let msg = format!("Failed to initialize CAGE CODEX backend: {err:#}");
                    eprintln!("{msg}");
                    show_error_dialog("CAGE CODEX", &msg);
                    std::process::exit(1);
                }
            }
        };

    let dashboard_url: Url = format!("http://{addr}/")
        .parse()
        .expect("valid loopback dashboard URL");

    let temp_wv_dir_slot: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    let temp_wv_dir_setup = temp_wv_dir_slot.clone();
    let was_minimized = Arc::new(AtomicBool::new(false));
    let was_minimized_ev = was_minimized.clone();

    let app = match tauri::Builder::default()
        .setup(move |app| {
            match build_main_window(app, "main", &dashboard_url, None) {
                Ok(_) => Ok(()),
                Err(first_err) => {
                    tracing::warn!(
                        "Primary WebView2 profile busy or failed ({first_err}); retrying with isolated session folder"
                    );
                    let fallback_dir = std::env::temp_dir()
                        .join(format!("cage-codex-wv2-{}", std::process::id()));
                    if let Ok(mut guard) = temp_wv_dir_setup.lock() {
                        *guard = Some(fallback_dir.clone());
                    }
                    let fallback_label = format!("main-{}", std::process::id());
                    build_main_window(app, &fallback_label, &dashboard_url, Some(fallback_dir))?;
                    Ok(())
                }
            }
        })
        .on_window_event(move |window, event| {
            if matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_)) {
                if let Some(wv) = window.app_handle().get_webview_window(window.label()) {
                    let minimized = wv.is_minimized().unwrap_or(false);
                    if was_minimized_ev.swap(minimized, Ordering::SeqCst) != minimized {
                        let js = if minimized {
                            "window.dispatchEvent(new CustomEvent('cage:minimized',{detail:true}))"
                        } else {
                            "window.dispatchEvent(new CustomEvent('cage:minimized',{detail:false}))"
                        };
                        let _ = wv.eval(js);
                    }
                }
            }
        })
        .build(tauri::generate_context!())
    {
        Ok(app) => {
            if let Ok(mut guard) = app_handle_slot.lock() {
                *guard = Some(app.handle().clone());
            }
            app
        }
        Err(err) => {
            let msg = format!("Failed to start CAGE CODEX UI window: {err:#}");
            eprintln!("{msg}");
            show_error_dialog("CAGE CODEX", &msg);
            if let Ok(mut guard) = shutdown_slot.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(());
                }
            }
            if let Ok(mut guard) = thread_slot.lock() {
                if let Some(handle) = guard.take() {
                    let _ = handle.join();
                }
            }
            std::process::exit(1);
        }
    };

    let shutdown_on_exit = shutdown_slot.clone();
    let thread_on_exit = thread_slot.clone();
    let temp_wv_on_exit = temp_wv_dir_slot.clone();
    app.run(move |_app_handle, event| {
        if let RunEvent::Exit = event {
            if let Ok(mut guard) = shutdown_on_exit.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(());
                }
            }
            if let Ok(mut guard) = thread_on_exit.lock() {
                if let Some(handle) = guard.take() {
                    let _ = handle.join();
                }
            }
            if let Ok(mut guard) = temp_wv_on_exit.lock() {
                if let Some(dir) = guard.take() {
                    let _ = std::fs::remove_dir_all(dir);
                }
            }
        }
    });
}
