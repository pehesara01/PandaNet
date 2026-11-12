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
