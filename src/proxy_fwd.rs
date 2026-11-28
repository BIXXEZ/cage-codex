use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{RwLock, oneshot};

use crate::models::ProxyScheme;
use crate::redact::redact_secrets;

/// Upstream proxy target + optional credentials for a single cage forwarder.
#[derive(Clone)]
pub struct UpstreamTarget {
    pub node_id: String,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl std::fmt::Debug for UpstreamTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpstreamTarget")
            .field("node_id", &self.node_id)
            .field("scheme", &self.scheme)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("has_auth", &self.username.is_some())
            .finish()
    }
}

/// Live traffic & reliability counters for a forwarder instance.
#[derive(Default)]
pub struct ForwarderStats {
    pub total_conns: AtomicU64,
    pub active_conns: AtomicU64,
    pub failed_conns: AtomicU64,
    pub bytes_tx: AtomicU64,
    pub bytes_rx: AtomicU64,
}

/// Handle controlling a running local HTTP/CONNECT forwarder bound to `127.0.0.1:<port>`.
pub struct ForwarderHandle {
    pub listen_port: u16,
    upstream: Arc<RwLock<Option<UpstreamTarget>>>,
    stats: Arc<ForwarderStats>,
    alive: Arc<AtomicBool>,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl ForwarderHandle {
    /// Start a new forwarder bound strictly to `127.0.0.1:<listen_port>`.
    pub async fn start(listen_port: u16, initial: Option<UpstreamTarget>) -> Result<Self> {
        let addr: SocketAddr = format!("127.0.0.1:{listen_port}").parse()?;
        let listener = TcpListener::bind(addr)
            .await
            .with_context(|| format!("bind local proxy forwarder on {addr}"))?;

        let upstream = Arc::new(RwLock::new(initial));
        let stats = Arc::new(ForwarderStats::default());
        let alive = Arc::new(AtomicBool::new(true));
        let (tx, mut rx) = oneshot::channel::<()>();

        let up_c = upstream.clone();
        let st_c = stats.clone();
        let al_c = alive.clone();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut rx => {
                        break;
                    }
                    accept_res = listener.accept() => {
                        match accept_res {
                            Ok((stream, _peer)) => {
                                let up = up_c.clone();
                                let st = st_c.clone();
                                tokio::spawn(async move {
                                    handle_client(stream, up, st).await;
                                });
                            }
                            Err(e) => {
                                tracing::warn!(port = listen_port, err = %e, "forwarder accept error");
                                tokio::time::sleep(Duration::from_millis(50)).await;
                            }
                        }
                    }
                }
            }
            al_c.store(false, Ordering::SeqCst);
        });

        Ok(Self {
            listen_port,
            upstream,
            stats,
            alive,
            shutdown_tx: Some(tx),
        })
    }

    /// Hot-swap the upstream proxy without dropping the local listening port.
    pub async fn set_upstream(&self, next: Option<UpstreamTarget>) {
        let mut guard = self.upstream.write().await;
        *guard = next;
    }

    /// Snapshot of forwarder counters `(total, active, failed, tx, rx)`.
    pub fn snapshot_stats(&self) -> (u64, u64, u64, u64, u64) {
        (
            self.stats.total_conns.load(Ordering::Relaxed),
            self.stats.active_conns.load(Ordering::Relaxed),
            self.stats.failed_conns.load(Ordering::Relaxed),
            self.stats.bytes_tx.load(Ordering::Relaxed),
            self.stats.bytes_rx.load(Ordering::Relaxed),
        )
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    /// Gracefully stop accepting new connections on this forwarder.
    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for ForwarderHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn handle_client(
    client: TcpStream,
    upstream_lock: Arc<RwLock<Option<UpstreamTarget>>>,
    stats: Arc<ForwarderStats>,
) {
    stats.total_conns.fetch_add(1, Ordering::Relaxed);
    stats.active_conns.fetch_add(1, Ordering::Relaxed);
    let _ = client.set_nodelay(true);

    let res = process_connection(client, upstream_lock, stats.clone()).await;
    if let Err(err) = res {
        stats.failed_conns.fetch_add(1, Ordering::Relaxed);
        tracing::debug!(error = %redact_secrets(&err.to_string()), "forwarder tunnel error");
    }
    stats.active_conns.fetch_sub(1, Ordering::Relaxed);
}

async fn process_connection(
    mut client: TcpStream,
    upstream_lock: Arc<RwLock<Option<UpstreamTarget>>>,
    stats: Arc<ForwarderStats>,
) -> Result<()> {
    let head = read_http_head(&mut client).await?;
    let head_str = String::from_utf8_lossy(&head);
    let mut lines = head_str.split("\r\n");
    let req_line = lines.next().unwrap_or_default().to_string();
    let headers: Vec<String> = lines
        .filter(|l| !l.is_empty())
        .map(|l| l.to_string())
        .collect();

    let upstream_opt = upstream_lock.read().await.clone();
    let Some(upstream) = upstream_opt else {
        let _ = client
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        bail!("no upstream node assigned (direct fallback disabled)");
    };

    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        let _ = client
            .write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n")
            .await;
        bail!("malformed HTTP request line");
    }

    let method = parts[0];
    let target = parts[1];
    let is_connect = method.eq_ignore_ascii_case("CONNECT");

    let mut remote = match upstream.scheme {
        ProxyScheme::Http => {
            tunnel_via_http_proxy(&upstream, &req_line, &headers, is_connect, &mut client).await?
        }
        ProxyScheme::Socks5h => {
            tunnel_via_socks5(
                &upstream,
                method,
                target,
                parts.get(2).copied().unwrap_or("HTTP/1.1"),
                &headers,
                is_connect,
                &mut client,
            )
            .await?
        }
    };

    let (tx, rx) = tokio::io::copy_bidirectional(&mut client, &mut remote).await?;
    stats.bytes_tx.fetch_add(tx, Ordering::Relaxed);
    stats.bytes_rx.fetch_add(rx, Ordering::Relaxed);
    Ok(())
}

async fn read_http_head(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(2048);
    let mut byte = [0u8; 1];
    let deadline = Duration::from_secs(15);
    tokio::time::timeout(deadline, async {
        while buf.len() < 65_536 {
            let n = stream.read(&mut byte).await?;
            if n == 0 {
                bail!("client closed before sending headers");
            }
            buf.push(byte[0]);
            if buf.ends_with(b"\r\n\r\n") {
                return Ok(());
            }
        }
        bail!("HTTP header exceeds 64KiB limit");
    })
    .await
    .context("timeout reading client HTTP head")??;
    Ok(buf)
}

async fn tunnel_via_http_proxy(
    upstream: &UpstreamTarget,
    req_line: &str,
    headers: &[String],
    is_connect: bool,
    client: &mut TcpStream,
) -> Result<TcpStream> {
    let mut remote = tokio::time::timeout(
        Duration::from_secs(12),
        TcpStream::connect((upstream.host.as_str(), upstream.port)),
    )
    .await
    .context("upstream TCP connect timeout")?
    .with_context(|| format!("connect upstream {}:{}", upstream.host, upstream.port))?;
    let _ = remote.set_nodelay(true);

    let mut out = String::with_capacity(512);
    out.push_str(req_line);
    out.push_str("\r\n");
    for h in headers {
        let low = h.to_ascii_lowercase();
        if low.starts_with("proxy-authorization:") || low.starts_with("proxy-connection:") {
            continue;
        }
        out.push_str(h);
        out.push_str("\r\n");
    }
    if let (Some(u), Some(p)) = (&upstream.username, &upstream.password) {
        if !u.is_empty() || !p.is_empty() {
            let tok = B64.encode(format!("{u}:{p}"));
            out.push_str(&format!("Proxy-Authorization: Basic {tok}\r\n"));
        }
    }
    if is_connect {
        out.push_str("Proxy-Connection: keep-alive\r\n");
    }
    out.push_str("\r\n");
    remote.write_all(out.as_bytes()).await?;

    if is_connect {
        let mut resp_buf = Vec::with_capacity(512);
        let mut b = [0u8; 1];
        tokio::time::timeout(Duration::from_secs(12), async {
            while resp_buf.len() < 16_384 {
                let n = remote.read(&mut b).await?;
                if n == 0 {
                    bail!("upstream closed during CONNECT");
                }
                resp_buf.push(b[0]);
                if resp_buf.ends_with(b"\r\n\r\n") {
                    return Ok(());
                }
            }
            bail!("upstream CONNECT response too large");
        })
        .await
        .context("upstream CONNECT read timeout")??;

        let status_ok = {
            let first = String::from_utf8_lossy(&resp_buf);
            let line0 = first.split("\r\n").next().unwrap_or("");
            line0.starts_with("HTTP/1.") && line0.contains(" 200 ")
        };
        if !status_ok {
            let _ = client.write_all(&resp_buf).await;
            bail!("upstream HTTP proxy rejected CONNECT");
        }
        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await?;
    }

    Ok(remote)
}

async fn tunnel_via_socks5(
    upstream: &UpstreamTarget,
    method: &str,
    target: &str,
    http_ver: &str,
    headers: &[String],
    is_connect: bool,
    client: &mut TcpStream,
) -> Result<TcpStream> {
    let (dest_host, dest_port, relative_target) = parse_destination(target, headers, is_connect)?;

    let mut remote = tokio::time::timeout(
        Duration::from_secs(12),
        TcpStream::connect((upstream.host.as_str(), upstream.port)),
    )
    .await
    .context("upstream SOCKS5 connect timeout")?
    .with_context(|| format!("connect SOCKS5 {}:{}", upstream.host, upstream.port))?;
    let _ = remote.set_nodelay(true);

    let has_creds = upstream
        .username
        .as_ref()
        .map(|u| !u.is_empty())
        .unwrap_or(false)
        || upstream
            .password
            .as_ref()
            .map(|p| !p.is_empty())
            .unwrap_or(false);

    if has_creds {
        remote.write_all(&[0x05, 0x02, 0x00, 0x02]).await?;
    } else {
        remote.write_all(&[0x05, 0x01, 0x00]).await?;
    }
    let mut method_resp = [0u8; 2];
    remote.read_exact(&mut method_resp).await?;
    if method_resp[0] != 0x05 {
        bail!("invalid SOCKS5 greeting version {}", method_resp[0]);
    }
    match method_resp[1] {
        0x00 => {}
        0x02 => {
            let u = upstream.username.as_deref().unwrap_or("");
            let p = upstream.password.as_deref().unwrap_or("");
            if u.len() > 255 || p.len() > 255 {
                bail!("SOCKS5 credential exceeds 255 bytes");
            }
            let mut auth_pkt = Vec::with_capacity(3 + u.len() + p.len());
            auth_pkt.push(0x01);
            auth_pkt.push(u.len() as u8);
            auth_pkt.extend_from_slice(u.as_bytes());
            auth_pkt.push(p.len() as u8);
            auth_pkt.extend_from_slice(p.as_bytes());
            remote.write_all(&auth_pkt).await?;
            let mut auth_resp = [0u8; 2];
            remote.read_exact(&mut auth_resp).await?;
            if auth_resp[1] != 0x00 {
                bail!("SOCKS5 authentication failed");
            }
        }
        other => bail!("SOCKS5 unsupported auth method 0x{other:02x}"),
    }

    // Build SOCKS5 CONNECT request; domain names use ATYP=0x03 so DNS resolves on the node.
    let mut req_pkt = Vec::with_capacity(7 + dest_host.len());
    req_pkt.extend_from_slice(&[0x05, 0x01, 0x00]);
    if let Ok(ip) = dest_host.parse::<IpAddr>() {
        match ip {
            IpAddr::V4(v4) => {
                req_pkt.push(0x01);
                req_pkt.extend_from_slice(&v4.octets());
            }
            IpAddr::V6(v6) => {
                req_pkt.push(0x04);
                req_pkt.extend_from_slice(&v6.octets());
            }
        }
    } else {
        if dest_host.len() > 255 {
            bail!("destination hostname too long for SOCKS5");
        }
        req_pkt.push(0x03);
        req_pkt.push(dest_host.len() as u8);
        req_pkt.extend_from_slice(dest_host.as_bytes());
    }
    req_pkt.extend_from_slice(&dest_port.to_be_bytes());
    remote.write_all(&req_pkt).await?;

    let mut hdr = [0u8; 4];
    remote.read_exact(&mut hdr).await?;
    if hdr[0] != 0x05 || hdr[1] != 0x00 {
        let _ = client
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n")
            .await;
        bail!("SOCKS5 CONNECT failed with code 0x{:02x}", hdr[1]);
    }
    // Drain variable BND.ADDR + BND.PORT
    match hdr[3] {
        0x01 => {
            let mut rest = [0u8; 6];
            remote.read_exact(&mut rest).await?;
        }
        0x04 => {
            let mut rest = [0u8; 18];
            remote.read_exact(&mut rest).await?;
        }
        0x03 => {
            let mut len = [0u8; 1];
            remote.read_exact(&mut len).await?;
            let mut rest = vec![0u8; len[0] as usize + 2];
            remote.read_exact(&mut rest).await?;
        }
        other => bail!("unknown SOCKS5 ATYP 0x{other:02x}"),
    }

    if is_connect {
        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await?;
    } else {
        let mut out = format!("{method} {relative_target} {http_ver}\r\n");
        for h in headers {
            let low = h.to_ascii_lowercase();
            if low.starts_with("proxy-authorization:") || low.starts_with("proxy-connection:") {
                continue;
            }
            out.push_str(h);
            out.push_str("\r\n");
        }
        out.push_str("\r\n");
        remote.write_all(out.as_bytes()).await?;
    }

    Ok(remote)
}

fn parse_destination(target: &str, headers: &[String], is_connect: bool) -> Result<(String, u16, String)> {
    if is_connect {
        if let Some((h, p)) = target.rsplit_once(':') {
            let host = h.trim_matches(|c| c == '[' || c == ']').to_string();
            let port: u16 = p.parse().context("invalid CONNECT port")?;
            return Ok((host, port, target.to_string()));
        }
        return Ok((target.to_string(), 443, target.to_string()));
    }

    if let Ok(parsed) = url::Url::parse(target) {
        let host = parsed.host_str().context("URL missing host")?.to_string();
        let port = parsed.port_or_known_default().unwrap_or(80);
        let mut path = parsed.path().to_string();
        if path.is_empty() {
            path = "/".to_string();
        }
        if let Some(q) = parsed.query() {
            path.push('?');
            path.push_str(q);
        }
        return Ok((host, port, path));
    }

    let host_hdr = headers
        .iter()
        .find(|h| h.to_ascii_lowercase().starts_with("host:"))
        .and_then(|h| h.split_once(':').map(|x| x.1.trim()))
        .context("plain HTTP request missing Host header")?;
    if let Some((h, p)) = host_hdr.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return Ok((h.to_string(), port, target.to_string()));
        }
    }
    Ok((host_hdr.to_string(), 80, target.to_string()))
}
