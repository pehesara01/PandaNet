//! Per-config URL latency test.
//!
//! To measure a config that is NOT the active tunnel we start a temporary,
//! lightweight Xray instance on a random port with just that one outbound,
//! run a real HTTP request through it, then tear it down. This is exactly
//! what V2Box / v2rayN do for their "test" buttons — the number is the real
//! tunnel round-trip, not a fake random value.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::link::ServerConfig;
use crate::process::{spawn_xray, XrayHandle};
use crate::xrayconf::{build_config, BuildOpts, CorePorts};
use crate::ProxyTarget;
use crate::latency::url_test;

fn free_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

fn wait_for_port(port: u16, timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    false
}

/// Result of a single per-config test.
pub struct TestOutcome {
    pub latency_ms: u64,
    pub log_tail: String,
}

impl TestOutcome {
    pub fn latency_ms(&self) -> u64 {
        self.latency_ms
    }
}

/// Test one server config end-to-end:
/// spawn a temporary Xray with `cfg` as the only outbound, then issue a real
/// HTTP request through its local SOCKS inbound.
pub fn test_server(
    xray_path: &Path,
    cfg: &ServerConfig,
    opts: BuildOpts,
    test_url: &str,
) -> Result<TestOutcome, String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("runtime: {}", e))?;

    let socks_port = free_port().map_err(|e| format!("no free port: {}", e))?;

    // lightweight instance: no stats, no api, no http inbound
    let mut opts = BuildOpts { with_stats: false, ..opts };
    // netmod parity: auto-pin self-signed / SNI-mismatched servers so the
    // test measures the real tunnel instead of dying on TLS verification
    crate::certpin::prepare_tls_mode(cfg, &mut opts);
    let conf = build_config(
        &ProxyTarget::Server(cfg.clone()),
        CorePorts { socks: socks_port, http: 0, api: 0 },
        opts,
    );

    let dir = std::env::temp_dir().join("pandanet-urltest");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let conf_path: PathBuf = dir.join(format!("test-{}.json", socks_port));
    let log_path: PathBuf = dir.join(format!("test-{}.log", socks_port));
    let bytes = serde_json::to_vec_pretty(&conf).map_err(|e| e.to_string())?;
    std::fs::write(&conf_path, bytes).map_err(|e| e.to_string())?;

    let handle: XrayHandle =
        spawn_xray(xray_path, &conf_path, &log_path).map_err(|e| format!("failed to start test core: {}", e))?;

    // Make sure the handle is dropped (process killed) whatever happens.
    struct Guard(XrayHandle);
    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.kill();
        }
    }
    let guard = Guard(handle);

    if !wait_for_port(socks_port, Duration::from_secs(4)) {
        let tail = crate::process::log_tail(&log_path, 6);
        let _ = std::fs::remove_file(&conf_path);
        let _ = std::fs::remove_file(&log_path);
        return Err(format!("test core did not start. {}", tail));
    }

    let result = rt.block_on(async {
        url_test(test_url, socks_port, Duration::from_secs(8)).await
    });

    let tail = crate::process::log_tail(&log_path, 6);
    let _ = std::fs::remove_file(&conf_path);
    let _ = std::fs::remove_file(&log_path);
    drop(guard);

    match result {
        Ok(ms) => Ok(TestOutcome { latency_ms: ms, log_tail: tail }),
        Err(e) => {
            if !tail.trim().is_empty() {
                Err(format!("{} | core log: {}", e, tail))
            } else {
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_port_is_bindable() {
        let p = free_port().unwrap();
        assert!(p > 0);
    }
}
