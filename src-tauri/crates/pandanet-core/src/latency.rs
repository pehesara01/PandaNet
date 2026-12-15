//! Latency measurement.
//!
//! Two metrics, both real:
//! - `tcp_ping`: DNS + TCP connect time to a host (bypasses the tunnel)
//! - `url_test`: full HTTP round trip THROUGH the local SOCKS tunnel —
//!   the same metric NetMod / V2Box show, so numbers are comparable.

use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Measure DNS + TCP connect time to host:port in milliseconds.
pub fn tcp_ping(host: &str, port: u16, timeout: Duration) -> std::io::Result<u64> {
    let start = Instant::now();
    let addr = format!("{}:{}", host, port);
    let addrs: Vec<std::net::SocketAddr> = std::net::ToSocketAddrs::to_socket_addrs(&addr)?
        .collect();
    let mut last_err = None;
    for a in addrs {
        match TcpStream::connect_timeout(&a, timeout) {
            Ok(_) => return Ok(start.elapsed().as_millis() as u64),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "no addresses resolved")))
}

/// Perform an HTTP request to `test_url` through the local SOCKS5 proxy and
/// return the round-trip time in milliseconds. This measures the REAL tunnel
/// latency (TLS + proxy protocol + remote processing), matching what other
/// clients (V2Box, NetMod, v2rayN) report.
pub async fn url_test(test_url: &str, socks_port: u16, timeout: Duration) -> Result<u64, String> {
    let proxy = reqwest::Proxy::all(format!("socks5h://127.0.0.1:{}", socks_port))
        .map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;

    let start = Instant::now();
    let resp = client
        .get(test_url)
        .header("User-Agent", "PandaNet/1.2")
        .send()
        .await
        .map_err(|e| format!("request through tunnel failed: {}", e))?;
    let status = resp.status();
    if status.is_success() || status.is_redirection() {
        Ok(start.elapsed().as_millis() as u64)
    } else {
        Err(format!("test endpoint returned HTTP {}", status.as_u16()))
    }
}

/// Same URL test but WITHOUT a proxy — direct connection, for comparison.
pub async fn url_test_direct(test_url: &str, timeout: Duration) -> Result<u64, String> {
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let start = Instant::now();
    let resp = client
        .get(test_url)
        .header("User-Agent", "PandaNet/1.2")
        .send()
        .await
        .map_err(|e| format!("direct request failed: {}", e))?;
    let status = resp.status();
    if status.is_success() || status.is_redirection() {
        Ok(start.elapsed().as_millis() as u64)
    } else {
        Err(format!("test endpoint returned HTTP {}", status.as_u16()))
    }
}

/// Outcome of the tunnel-verification ladder (see `verify_tunnel`).
#[derive(Debug, Clone)]
pub struct VerifyOutcome {
    /// A full HTTP round trip through the tunnel succeeded.
    pub url_verified: bool,
    /// The local SOCKS inbound accepted a SOCKS5 handshake (engine alive
    /// and listening, but no URL passed through).
    pub socks_alive: bool,
    /// Latency of the first successful URL test (None when unverified).
    pub latency_ms: Option<u64>,
    /// Which URL finally passed (diagnostics only).
    pub via: Option<String>,
}

impl VerifyOutcome {
    /// A real, verified tunnel.
    pub fn verified(&self) -> bool {
        self.url_verified
    }
}

/// SOCKS5 greeting: connect to the inbound, complete method negotiation
/// (no auth). Proves the engine is not just alive but actually serving
/// the SOCKS protocol.
pub async fn socks_handshake(port: u16, timeout: Duration) -> Result<(), String> {
    let fut = tokio::net::TcpStream::connect(("127.0.0.1", port));
    let mut stream = tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| "socks listener: timed out".to_string())?
        .map_err(|e| format!("socks listener not accepting: {}", e))?;
    // greeting: VER=5, 1 method, NO AUTH (0x00)
    use tokio::io::AsyncWriteExt;
    let _ = stream.set_nodelay(true);
    stream
        .write_all(&[0x05, 0x01, 0x00])
        .await
        .map_err(|e| format!("socks write failed: {}", e))?;
    let mut buf = [0u8; 2];
    use tokio::io::AsyncReadExt;
    tokio::time::timeout(timeout, stream.read_exact(&mut buf))
        .await
        .map_err(|_| "socks handshake: no reply (engine hung?)".to_string())?
        .map_err(|e| format!("socks read failed: {}", e))?;
    if buf[0] != 0x05 {
        return Err(format!("not a SOCKS5 listener (reply 0x{:02x})", buf[0]));
    }
    Ok(())
}

/// The verification ladder (v2.0.1).
///
/// Free-net / SNI-restricted servers only relay a handful of destinations,
/// so a single fixed test URL produces false negatives that tear down a
/// perfectly working engine. Try, in order:
///
/// 1. the user's configured test URL through the tunnel
/// 2. well-known 204/trace endpoints (gstatic, cloudflare, microsoft)
/// 3. the config's own SNI host (the one destination the server's
///    zero-rating almost certainly still proxies)
///
/// Independently, a raw SOCKS5 handshake tells us whether the engine is
/// alive and serving. The caller decides: strict mode fails the
/// connection when `url_verified == false`; smart mode connects with an
/// "unverified" warning when only the handshake passed (engine healthy,
/// destination restricted).
pub async fn verify_tunnel(
    test_url: &str,
    sni_host: Option<&str>,
    socks_port: u16,
    timeout: Duration,
) -> VerifyOutcome {
    let socks_alive = socks_handshake(socks_port, Duration::from_secs(3)).await.is_ok();

    let mut candidates: Vec<String> = vec![test_url.trim().to_string()];
    const FALLBACKS: [&str; 3] = [
        "https://www.gstatic.com/generate_204",
        "https://www.cloudflare.com/cdn-cgi/trace",
        "https://www.microsoft.com/robots.txt",
    ];
    for f in FALLBACKS {
        if !candidates.iter().any(|c| c == f) {
            candidates.push(f.to_string());
        }
    }
    if let Some(host) = sni_host {
        if !host.is_empty() && !host.parse::<std::net::IpAddr>().is_ok() {
            let url = format!("https://{}/robots.txt", host);
            if !candidates.contains(&url) {
                candidates.push(url);
            }
        }
    }

    for url in &candidates {
        if url.is_empty() || !url.starts_with("http") {
            continue;
        }
        match url_test(url, socks_port, timeout).await {
            Ok(ms) => {
                return VerifyOutcome {
                    url_verified: true,
                    socks_alive: true,
                    latency_ms: Some(ms),
                    via: Some(url.clone()),
                }
            }
            Err(_) => continue,
        }
    }

    VerifyOutcome {
        url_verified: false,
        socks_alive,
        latency_ms: None,
        via: None,
    }
}
