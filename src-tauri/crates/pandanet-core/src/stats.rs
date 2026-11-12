//! Traffic stats via `xray api statsquery`.
//!
//! We avoid a gRPC client entirely: the Xray binary itself can query the
//! StatsService of a running instance ("xray api statsquery --server=...").
//! We call it once a second, parse the JSON counters and compute deltas.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TrafficCounters {
    /// Bytes received by the local socks inbound and sent back to apps
    /// (i.e. what the user downloaded) — cumulative since xray start.
    pub downlink: u64,
    /// Bytes the user uploaded — cumulative.
    pub uplink: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct StatsDelta {
    pub down_bps: f64,
    pub up_bps: f64,
    pub down_bytes: u64,
    pub up_bytes: u64,
}

#[derive(Debug, Deserialize)]
struct StatsQueryResponse {
    #[serde(default)]
    stat: Vec<StatItem>,
}

#[derive(Debug, Deserialize)]
struct StatItem {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: serde_json::Value,
}

fn value_u64(v: &serde_json::Value) -> u64 {
    match v {
        serde_json::Value::Number(n) => n.as_u64().unwrap_or(0),
        serde_json::Value::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

#[cfg(windows)]
fn no_window(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(not(windows))]
fn no_window(cmd: &mut Command) -> &mut Command {
    cmd
}

/// Query the running xray for cumulative traffic counters.
///
/// Sums BOTH local inbounds (socks-in + http-in): apps may use either
/// proxy, both reflect tunnel traffic.
pub fn query_traffic(xray_path: &Path, api_port: u16) -> std::io::Result<TrafficCounters> {
    let server = format!("127.0.0.1:{}", api_port);
    let out = no_window(&mut Command::new(xray_path))
        .args(["api", "statsquery", "--server"])
        .arg(&server)
        .output()?;

    if !out.status.success() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("statsquery failed: {}", String::from_utf8_lossy(&out.stderr)),
        ));
    }
    let txt = String::from_utf8_lossy(&out.stdout);
    let resp: StatsQueryResponse = serde_json::from_str(txt.trim())?;

    let mut counters = TrafficCounters::default();
    for item in resp.stat {
        let v = value_u64(&item.value);
        match item.name.as_str() {
            n if n.ends_with(">>>traffic>>>downlink") && (n.starts_with("inbound>>>socks-in") || n.starts_with("inbound>>>http-in")) => counters.downlink += v,
            n if n.ends_with(">>>traffic>>>uplink") && (n.starts_with("inbound>>>socks-in") || n.starts_with("inbound>>>http-in")) => counters.uplink += v,
            _ => {}
        }
    }
    Ok(counters)
}

/// A poller that computes per-second deltas from cumulative counters.
pub struct StatsPoller {
    xray_path: PathBuf,
    api_port: u16,
    last: Option<TrafficCounters>,
}

impl StatsPoller {
    pub fn new(xray_path: PathBuf, api_port: u16) -> Self {
        Self {
            xray_path,
            api_port,
            last: None,
        }
    }

    /// Poll once. Returns None if the query failed (xray may be busy).
    pub fn poll(&mut self) -> std::io::Result<StatsDelta> {
        let cur = query_traffic(&self.xray_path, self.api_port)?;
        let delta = match self.last {
            None => StatsDelta {
                down_bps: 0.0,
                up_bps: 0.0,
                down_bytes: 0,
                up_bytes: 0,
            },
            Some(prev) => {
                let d = cur.downlink.saturating_sub(prev.downlink);
                let u = cur.uplink.saturating_sub(prev.uplink);
                StatsDelta {
                    down_bps: d as f64,
                    up_bps: u as f64,
                    down_bytes: d,
                    up_bytes: u,
                }
            }
        };
        self.last = Some(cur);
        Ok(delta)
    }
}

/// Parse all raw counters (used by tests to inspect naming).
pub fn query_all(xray_path: &Path, api_port: u16) -> std::io::Result<HashMap<String, u64>> {
    let server = format!("127.0.0.1:{}", api_port);
    let out = no_window(&mut Command::new(xray_path))
        .args(["api", "statsquery", "--server"])
        .arg(&server)
        .output()?;
    if !out.status.success() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("statsquery failed: {}", String::from_utf8_lossy(&out.stderr)),
        ));
    }
    let txt = String::from_utf8_lossy(&out.stdout);
    let resp: StatsQueryResponse = serde_json::from_str(txt.trim())?;
    Ok(resp.stat.into_iter().map(|i| (i.name, value_u64(&i.value))).collect())
}
