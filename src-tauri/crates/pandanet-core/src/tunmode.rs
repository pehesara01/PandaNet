//! VPN (TUN) mode — the system-wide layer, v1.4.
//!
//! Architecture (same as v2rayN's TUN mode): the proven Xray engine keeps
//! serving the SOCKS inbound, and a second open-source component —
//! sing-box — runs ONLY as the TUN layer:
//!
//! ```text
//!   any app ──► wintun "PandaNet" ──► sing-box (TUN→SOCKS) ──► Xray socks
//!              198.18.0.1/30            in                    127.0.0.1:socks
//!                                                                     │
//!                                                        VLESS+TLS (cert pinned)
//!                                                                     ▼
//!                                                                  server
//! ```
//!
//! Why sing-box and not xjasonlyu/tun2socks: tun2socks forwards TCP/UDP
//! but drops ICMP, so `ping` never works. sing-box (1.13+) can answer
//! ICMP echo requests directly (`reject` + `method: reply`) — the user's
//! number-one sanity check ("ping google.com") works in VPN mode.
//!
//! The config generated here was validated against a real sing-box
//! 1.14.4 binary (`sing-box check`) — see tests/integration.rs.

use std::net::IpAddr;

use serde_json::{json, Value};

/// Options for the generated sing-box TUN config.
#[derive(Debug, Clone)]
pub struct TunOpts {
    /// Route everything strictly (blocks Windows multihomed DNS leaks).
    pub strict_route: bool,
    /// DNS-over-HTTPS endpoint used through the tunnel (ip, not domain —
    /// no bootstrap resolution needed).
    pub dns_ip: String,
    /// "doh" (default): resolve via DoH through the tunnel — the ISP
    /// never sees a query. "local": plain UDP DNS direct — for
    /// SNI-restricted servers that drop non-443 traffic (metadata is
    /// visible to the ISP; the tunnel itself still carries all app data).
    pub dns_mode: String,
}

impl Default for TunOpts {
    fn default() -> Self {
        Self {
            strict_route: true,
            dns_ip: "1.1.1.1".into(),
            dns_mode: "doh".into(),
        }
    }
}

/// Resolve the VPN server host before the TUN routes exist (system DNS,
/// direct). Every address must be excluded from the TUN routes or the
/// tunnel would route its own traffic into itself (deadlock loop).
pub fn resolve_server_ips(host: &str) -> Vec<IpAddr> {
    // already an IP? no resolution needed
    if let Ok(ip) = host.parse::<IpAddr>() {
        return vec![ip];
    }
    use std::net::ToSocketAddrs;
    match (host, 0u16).to_socket_addrs() {
        Ok(iter) => {
            let mut ips: Vec<IpAddr> = iter.filter_map(|a| match a.ip() {
                IpAddr::V4(_) => Some(a.ip()),
                // v6 is not routed through the TUN (v4-only tunnel) — but
                // excluding it is harmless and future-proof
                IpAddr::V6(_) => Some(a.ip()),
            }).collect();
            ips.dedup();
            ips
        }
        Err(_) => Vec::new(),
    }
}

/// Build the sing-box config for the TUN layer.
///
/// `server_ips` are excluded from `auto_route` (the Xray→server uplink
/// must leave through the physical adapter, never the TUN).
pub fn build_singbox_config(
    server_ips: &[IpAddr],
    socks_port: u16,
    opts: &TunOpts,
) -> Value {
    let excludes: Vec<String> = server_ips
        .iter()
        .map(|ip| match ip {
            IpAddr::V4(v4) => format!("{}/32", v4),
            IpAddr::V6(v6) => format!("{}/128", v6),
        })
        .collect();

    let mut tun = json!({
        "type": "tun",
        "tag": "tun-in",
        "interface_name": "PandaNet",
        "address": ["198.18.0.1/30"],
        "mtu": 9000,
        // all traffic → TUN (sing-box adds the routes, removes them on exit)
        "auto_route": true,
        // no IPv6 tunnel: v4-only (matches the free-net reality); Windows
        // falls back to A records via the dns strategy below.
        "route_exclude_address": excludes,
        // hijack every DNS packet on the TUN + set the adapter DNS —
        // Windows never leaks a plain-text query to the ISP.
        "dns_mode": "hijack",
    });
    tun["strict_route"] = json!(opts.strict_route);

    let local_dns = json!({ "type": "udp", "tag": "local-dns", "server": opts.dns_ip });
    let doh_dns = json!({ "type": "https", "tag": "proxy-dns", "server": opts.dns_ip, "detour": "proxy" });
    // NB: exactly one server per tag (sing-box rejects duplicates):
    // "local" mode resolves direct; "doh" adds the tunneled resolver.
    let (servers, resolver) = if opts.dns_mode == "local" {
        // plain UDP DNS direct — restricted servers stay usable; the ISP
        // sees queries but never the (still-encrypted) app traffic
        (vec![local_dns.clone()], "local-dns")
    } else {
        // DoH through the tunnel + the plain bootstrap resolver the
        // route block references (default_domain_resolver: local-dns)
        (vec![doh_dns, local_dns], "proxy-dns")
    };

    json!({
        "log": { "level": "warn", "timestamp": true },
        "dns": {
            "servers": servers,
            "final": resolver,
            "strategy": "ipv4_only"
        },
        "inbounds": [tun],
        "outbounds": [
            // everything goes to Xray's proven SOCKS inbound
            { "type": "socks", "tag": "proxy", "server": "127.0.0.1", "server_port": socks_port, "version": "5" },
            { "type": "direct", "tag": "direct" }
        ],
        "route": {
            "rules": [
                // THE ping fix: answer ICMP echo requests locally so
                // `ping google.com` shows replies (tun2socks cannot do this)
                { "network": "icmp", "action": "reject", "method": "reply" }
            ],
            "final": "proxy",
            "auto_detect_interface": true,
            "default_domain_resolver": "local-dns"
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_shape_matches_validated_schema() {
        let cfg = build_singbox_config(&["104.64.213.182".parse().unwrap()], 10808, &TunOpts::default());
        // tun inbound
        assert_eq!(cfg["inbounds"][0]["type"], json!("tun"));
        assert_eq!(cfg["inbounds"][0]["interface_name"], json!("PandaNet"));
        assert_eq!(cfg["inbounds"][0]["auto_route"], json!(true));
        assert_eq!(cfg["inbounds"][0]["strict_route"], json!(true));
        assert_eq!(cfg["inbounds"][0]["dns_mode"], json!("hijack"));
        assert_eq!(cfg["inbounds"][0]["mtu"], json!(9000));
        // socks outbound points at the xray inbound
        assert_eq!(cfg["outbounds"][0]["type"], json!("socks"));
        assert_eq!(cfg["outbounds"][0]["server"], json!("127.0.0.1"));
        assert_eq!(cfg["outbounds"][0]["server_port"], json!(10808));
        // ping replies enabled
        assert_eq!(cfg["route"]["rules"][0]["network"], json!("icmp"));
        assert_eq!(cfg["route"]["rules"][0]["method"], json!("reply"));
        // DNS final = through the tunnel
        assert_eq!(cfg["dns"]["final"], json!("proxy-dns"));
        assert_eq!(cfg["dns"]["strategy"], json!("ipv4_only"));
    }

    #[test]
    fn server_ip_is_excluded_from_tun_routes() {
        let cfg = build_singbox_config(
            &["104.64.213.182".parse().unwrap(), "2001:db8::1".parse().unwrap()],
            10808,
            &TunOpts::default(),
        );
        assert_eq!(
            cfg["inbounds"][0]["route_exclude_address"],
            json!(["104.64.213.182/32", "2001:db8::1/128"]),
            "server addresses must never route into the TUN (loop guard)"
        );
    }

    #[test]
    fn no_server_ips_means_no_excludes() {
        let cfg = build_singbox_config(&[], 10808, &TunOpts::default());
        assert_eq!(cfg["inbounds"][0]["route_exclude_address"], json!([]));
    }

    #[test]
    fn strict_route_can_be_disabled() {
        let cfg = build_singbox_config(&[], 10808, &TunOpts { strict_route: false, ..Default::default() });
        assert_eq!(cfg["inbounds"][0]["strict_route"], json!(false));
    }

    #[test]
    fn local_dns_mode_resolves_direct() {
        // v2.0.1: restricted servers drop the DoH endpoint — "local"
        // mode must resolve via plain UDP direct and still hijack port 53.
        let cfg = build_singbox_config(
            &[],
            10808,
            &TunOpts { dns_mode: "local".into(), dns_ip: "8.8.8.8".into(), ..Default::default() },
        );
        assert_eq!(cfg["dns"]["final"], json!("local-dns"));
        // exactly one server in local mode (duplicate tags are rejected)
        assert_eq!(cfg["dns"]["servers"].as_array().unwrap().len(), 1);
        assert_eq!(cfg["dns"]["servers"][0]["type"], json!("udp"));
        assert_eq!(cfg["dns"]["strategy"], json!("ipv4_only"));
        // the hijack itself stays on: Windows still never leaks past the adapter
        assert_eq!(cfg["inbounds"][0]["dns_mode"], json!("hijack"));
    }

    #[test]
    fn doh_mode_default_shape() {
        let cfg = build_singbox_config(&[], 10808, &TunOpts::default());
        assert_eq!(cfg["dns"]["final"], json!("proxy-dns"));
        assert_eq!(cfg["dns"]["servers"][0]["type"], json!("https"));
        assert_eq!(cfg["dns"]["servers"][0]["detour"], json!("proxy"));
    }

    #[test]
    fn host_resolution_extracts_ips() {
        // plain IP passes through
        let ips = resolve_server_ips("104.64.213.182");
        assert_eq!(ips, vec!["104.64.213.182".parse::<IpAddr>().unwrap()]);
        // unresolvable host → empty (caller decides; we still connect but
        // cannot exclude — the watchdog catches routing loops)
        assert!(resolve_server_ips("this-host-does-not-exist.invalid").is_empty());
        // localhost resolves (CI-safe)
        let local = resolve_server_ips("localhost");
        assert!(!local.is_empty());
    }
}
