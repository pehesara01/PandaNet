//! Local JSON persistence: configs, settings, usage.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::link::ServerConfig;

fn d_true() -> bool {
    true
}
fn d_mux_concurrency() -> i32 {
    8
}
fn d_frag_packets() -> String {
    "tlshello".into()
}
fn d_frag_length() -> String {
    "100-200".into()
}
fn d_frag_interval() -> String {
    "10-20".into()
}
fn d_test_url() -> String {
    "https://www.gstatic.com/generate_204".into()
}
fn d_dns_ip() -> String {
    "1.1.1.1".into()
}
fn d_dns_mode() -> String {
    // "doh": DNS-over-HTTPS through the tunnel (default, no ISP leak)
    // "local": plain UDP DNS direct — for servers that only relay
    //          port-443 traffic and drop the DoH endpoint
    "doh".into()
}
fn d_routing_mode() -> String {
    "rule".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub socks_port: u16,
    pub http_port: u16,
    pub api_port: u16,
    pub set_system_proxy: bool,
    pub auto_connect: bool,
    pub minimize_to_tray: bool,
    pub launch_at_startup: bool,
    pub sniffing: bool,
    pub bypass_lan: bool,
    // ---- v1.2 advanced settings (all defaulting for old stores) ----
    /// Bind local inbounds to 0.0.0.0 so LAN devices can share the tunnel.
    #[serde(default)]
    pub allow_lan: bool,
    /// "rule" | "global"
    #[serde(default = "d_routing_mode")]
    pub routing_mode: String,
    /// Rule mode: block ad domains via geosite.
    #[serde(default)]
    pub block_ads: bool,
    #[serde(default)]
    pub mux_enabled: bool,
    #[serde(default = "d_mux_concurrency")]
    pub mux_concurrency: i32,
    #[serde(default)]
    pub tcp_fast_open: bool,
    /// Force allowInsecure (skip TLS certificate verification).
    #[serde(default)]
    pub allow_insecure: bool,
    /// TLS fragmentation — DPI bypass (NetMod-style "fragment").
    #[serde(default)]
    pub fragment_enabled: bool,
    #[serde(default = "d_frag_packets")]
    pub fragment_packets: String,
    #[serde(default = "d_frag_length")]
    pub fragment_length: String,
    #[serde(default = "d_frag_interval")]
    pub fragment_interval: String,
    /// Resolve DNS through the tunnel (leak protection).
    #[serde(default = "d_true")]
    pub protect_dns: bool,
    /// Endpoint used for real URL latency tests.
    #[serde(default = "d_test_url")]
    pub test_url: String,
    /// v2.0.1: hard-fail the connection when no URL passes through the
    /// tunnel. When false (default), the app connects with an explicit
    /// "unverified" warning instead — restricted-routing free-net
    /// servers stay usable, and the UI always shows the real state.
    #[serde(default)]
    pub strict_verify: bool,
    /// Re-connect automatically if the core dies.
    #[serde(default = "d_true")]
    pub auto_reconnect: bool,
    /// Desktop notifications for connect/disconnect/errors.
    #[serde(default = "d_true")]
    pub notifications: bool,
    // ---- v1.4 VPN (TUN) mode ----
    /// System-wide VPN mode (wintun TUN + sing-box). When true the app
    /// routes ALL traffic (any app, UDP, ping replies) through the
    /// tunnel instead of only setting the system proxy.
    #[serde(default)]
    pub vpn_mode: bool,
    /// strict_route for the TUN layer (blocks Windows multihomed DNS
    /// leaks; can break rare setups like VirtualBox host networks).
    #[serde(default = "d_true")]
    pub strict_route: bool,
    // ---- v2.0.1 VPN DNS ----
    /// TUN-mode DNS endpoint (DoH server or plain-DNS resolver IP).
    #[serde(default = "d_dns_ip")]
    pub dns_ip: String,
    /// "doh" = DoH through the tunnel (default) | "local" = plain UDP
    /// DNS direct (fallback for SNI-restricted servers).
    #[serde(default = "d_dns_mode")]
    pub dns_mode: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            socks_port: 10808,
            http_port: 10809,
            api_port: 15490,
            set_system_proxy: true,
            auto_connect: false,
            minimize_to_tray: true,
            launch_at_startup: false,
            sniffing: true,
            bypass_lan: true,
            allow_lan: false,
            routing_mode: d_routing_mode(),
            block_ads: false,
            mux_enabled: false,
            mux_concurrency: d_mux_concurrency(),
            tcp_fast_open: false,
            allow_insecure: false,
            fragment_enabled: false,
            fragment_packets: d_frag_packets(),
            fragment_length: d_frag_length(),
            fragment_interval: d_frag_interval(),
            protect_dns: true,
            test_url: d_test_url(),
            strict_verify: false,
            auto_reconnect: true,
            notifications: true,
            vpn_mode: false,
            strict_route: true,
            dns_ip: d_dns_ip(),
            dns_mode: d_dns_mode(),
        }
    }
}

/// A stored subscription source.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub url: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub last_update: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UsageEntry {
    #[serde(default)]
    pub down: u64,
    #[serde(default)]
    pub up: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub total_down: u64,
    #[serde(default)]
    pub total_up: u64,
    #[serde(default)]
    pub per_config: std::collections::BTreeMap<String, UsageEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppStore {
    #[serde(default)]
    pub configs: Vec<ServerConfig>,
    #[serde(default)]
    pub selected: Option<String>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub usage: Usage,
    #[serde(default)]
    pub subscriptions: Vec<Subscription>,
}

impl AppStore {
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(txt) => serde_json::from_str(&txt).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp: PathBuf = path.with_extension("tmp");
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    pub fn add_config(&mut self, cfg: ServerConfig) -> bool {
        // dedupe
        if self.configs.iter().any(|c| crate::link::is_duplicate(c, &cfg)) {
            return false;
        }
        let is_first = self.configs.is_empty();
        self.configs.push(cfg);
        if is_first {
            self.selected = Some(self.configs[0].id.clone());
        }
        true
    }

    pub fn remove_config(&mut self, id: &str) {
        self.configs.retain(|c| c.id != id);
        if let Some(sel) = &self.selected {
            if sel == id {
                self.selected = self.configs.first().map(|c| c.id.clone());
            }
        }
        self.usage.per_config.remove(id);
    }

    pub fn record_usage(&mut self, config_id: Option<&str>, down: u64, up: u64) {
        self.usage.total_down += down;
        self.usage.total_up += up;
        if let Some(id) = config_id {
            let entry = self.usage.per_config.entry(id.to_string()).or_default();
            entry.down += down;
            entry.up += up;
        }
    }

    /// Add (or touch) a subscription source. Returns false if it already existed.
    pub fn upsert_subscription(&mut self, url: &str, name: Option<String>) -> bool {
        if let Some(existing) = self.subscriptions.iter_mut().find(|s| s.url == url) {
            existing.last_update = Some(now_ms());
            false
        } else {
            self.subscriptions.push(Subscription {
                url: url.to_string(),
                name,
                last_update: Some(now_ms()),
            });
            true
        }
    }

    pub fn remove_subscription(&mut self, url: &str) {
        self.subscriptions.retain(|s| s.url != url);
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
