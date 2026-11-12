//! Generate the Xray-core JSON config for a tunnel.
//!
//! Layout:
//! - SOCKS5 inbound  on 127.0.0.1:<socks> (udp enabled) — 0.0.0.0 when LAN sharing
//! - HTTP  inbound  on 127.0.0.1:<http>  (omitted when port == 0)
//! - dokodemo-door API inbound on 127.0.0.1:<api> (StatsService, only with stats)
//! - outbounds: proxy (first = default), [fragment], direct, block
//! - routing: api -> api handler, private IPs -> direct (rule mode), ads -> block
//! - dns: remote resolver routed through the tunnel when DNS protection is on

use crate::link::{Protocol, ServerConfig};
use crate::ProxyTarget;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy)]
pub struct CorePorts {
    pub socks: u16,
    pub http: u16,
    pub api: u16,
}

/// How traffic is routed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RoutingMode {
    /// Rule-based: LAN/private stays direct, optionally ads are blocked.
    #[default]
    Rule,
    /// Everything goes through the tunnel.
    Global,
}

impl RoutingMode {
    pub fn parse(s: &str) -> Self {
        if s.eq_ignore_ascii_case("global") {
            RoutingMode::Global
        } else {
            RoutingMode::Rule
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            RoutingMode::Rule => "rule",
            RoutingMode::Global => "global",
        }
    }
}

/// TLS fragmentation (DPI bypass) options — see the Xray freedom `fragment` setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentOpts {
    /// "tlshello" or a packet range like "1-3"
    pub packets: String,
    /// e.g. "100-200"
    pub length: String,
    /// e.g. "10-20"
    pub interval: String,
}

impl Default for FragmentOpts {
    fn default() -> Self {
        Self {
            packets: "tlshello".into(),
            length: "100-200".into(),
            interval: "10-20".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BuildOpts {
    pub sniffing: bool,
    /// Rule mode: keep private/LAN IPs direct.
    pub bypass_lan: bool,
    /// Bind local inbounds to 0.0.0.0 so other devices can share the tunnel.
    pub allow_lan: bool,
    pub routing_mode: RoutingMode,
    /// Rule mode: block known ad domains (geosite:category-ads-all).
    pub block_ads: bool,
    /// Multiplexing (ignored for XTLS Vision flows — incompatible).
    pub mux: bool,
    pub mux_concurrency: i32,
    pub tcp_fast_open: bool,
    /// Force skip certificate verification — implemented as automatic
    /// certificate PINNING (`pinnedPeerCertSha256`), because Xray v26
    /// removed `allowInsecure` entirely.
    pub allow_insecure: bool,
    /// Hex SHA-256 of the server's leaf certificate (skip-verify mode).
    pub pinned_cert_sha256: Option<String>,
    pub fragment: Option<FragmentOpts>,
    /// Route DNS through the tunnel to prevent leaks.
    pub protect_dns: bool,
    /// Include the stats/api plumbing (main tunnel). False = lightweight instance.
    pub with_stats: bool,
}

impl Default for BuildOpts {
    fn default() -> Self {
        Self {
            sniffing: true,
            bypass_lan: true,
            allow_lan: false,
            routing_mode: RoutingMode::Rule,
            block_ads: false,
            mux: false,
            mux_concurrency: 8,
            tcp_fast_open: false,
            allow_insecure: false,
            pinned_cert_sha256: None,
            fragment: None,
            protect_dns: true,
            with_stats: true,
        }
    }
}

fn is_vision_flow(cfg: &ServerConfig) -> bool {
    cfg.meta
        .flow
        .as_deref()
        .map(|f| f.contains("vision"))
        .unwrap_or(false)
}

fn stream_settings(cfg: &ServerConfig, opts: &BuildOpts) -> Value {
    let mut ss = json!({ "network": cfg.network });

    match cfg.security.as_str() {
        "tls" => {
            let mut tls = json!({
                "serverName": cfg.sni.clone().unwrap_or_else(|| cfg.host.clone()),
            });
            // Xray v26 REMOVED allowInsecure. Skip-verify (explicit or the
            // v1.3 auto-pin for self-signed / SNI-mismatched servers) is
            // implemented by pinning the server certificate fingerprint.
            if let Some(pcs) = &opts.pinned_cert_sha256 {
                tls["pinnedPeerCertSha256"] = json!(pcs);
            }
            if let Some(fp) = &cfg.meta.fingerprint {
                tls["fingerprint"] = json!(fp);
            }
            if let Some(alpn) = &cfg.meta.alpn {
                tls["alpn"] = json!(alpn.split(',').map(|s| s.trim()).collect::<Vec<_>>());
            }
            ss["security"] = json!("tls");
            ss["tlsSettings"] = tls;
        }
        "reality" => {
            let mut reality = json!({
                "serverName": cfg.sni.clone().unwrap_or_else(|| cfg.host.clone()),
                "publicKey": cfg.meta.public_key.clone().unwrap_or_default(),
                "shortId": cfg.meta.short_id.clone().unwrap_or_default(),
                "fingerprint": cfg.meta.fingerprint.clone().unwrap_or_else(|| "chrome".into()),
            });
            if let Some(alpn) = &cfg.meta.alpn {
                reality["alpn"] = json!(alpn.split(',').map(|s| s.trim()).collect::<Vec<_>>());
            }
            ss["security"] = json!("reality");
            ss["realitySettings"] = reality;
        }
        _ => {
            ss["security"] = json!("none");
        }
    }

    match cfg.network.as_str() {
        "ws" => {
            let mut ws = json!({});
            if let Some(p) = &cfg.meta.path {
                ws["path"] = json!(p);
            }
            if let Some(h) = &cfg.meta.host_header {
                ws["headers"] = json!({ "Host": h });
            }
            ss["wsSettings"] = ws;
        }
        "grpc" => {
            ss["grpcSettings"] = json!({
                "serviceName": cfg.meta.service_name.clone().or_else(|| cfg.meta.path.clone()).unwrap_or_default(),
                "multiMode": false,
            });
        }
        "http" => {
            let mut h2 = json!({});
            if let Some(p) = &cfg.meta.path {
                h2["path"] = json!(p);
            }
            if let Some(h) = &cfg.meta.host_header {
                h2["host"] = json!([h]);
            }
            ss["httpSettings"] = h2;
        }
        _ => {
            // tcp (optionally with headerType obfuscation)
            if let Some(ht) = &cfg.meta.header_type {
                if ht == "http" {
                    ss["tcpSettings"] = json!({
                        "header": {
                            "type": "http",
                            "request": {
                                "path": [cfg.meta.path.clone().unwrap_or_else(|| "/".into())],
                                "headers": { "Host": [cfg.meta.host_header.clone().unwrap_or_else(|| cfg.host.clone())] }
                            }
                        }
                    });
                }
            }
        }
    }

    // socket options
    let mut sockopt = json!({});
    if opts.tcp_fast_open {
        sockopt["tcpFastOpen"] = json!(true);
    }
    let fragmenting = opts.fragment.is_some() && cfg.security != "none";
    if fragmenting {
        // route the connection through the freedom `fragment` outbound first
        sockopt["dialerProxy"] = json!("fragment");
    }
    if sockopt.as_object().map(|m| !m.is_empty()).unwrap_or(false) {
        ss["sockopt"] = sockopt;
    }

    ss
}

fn proxy_outbound(cfg: &ServerConfig, opts: &BuildOpts) -> Value {
    let stream = stream_settings(cfg, opts);
    let settings = match cfg.protocol {
        Protocol::Vless => {
            let mut user = json!({
                "id": cfg.meta.uuid.clone().unwrap_or_default(),
                "encryption": cfg.meta.encryption.clone().unwrap_or_else(|| "none".into()),
                "level": 0,
            });
            // CRITICAL: pass the flow (e.g. xtls-rprx-vision) — servers that
            // require Vision reject clients that omit it. Panels often emit
            // flow=none / flow="" for plain TLS links: Xray rejects a literal
            // "none" flow, so treat it as no flow.
            if let Some(flow) = cfg.meta.flow.as_deref() {
                let flow = flow.trim();
                if !flow.is_empty() && !flow.eq_ignore_ascii_case("none") {
                    user["flow"] = json!(flow);
                }
            }
            json!({
                "vnext": [{
                    "address": cfg.host,
                    "port": cfg.port,
                    "users": [user]
                }]
            })
        }
        Protocol::Vmess => json!({
            "vnext": [{
                "address": cfg.host,
                "port": cfg.port,
                "users": [{
                    "id": cfg.meta.uuid.clone().unwrap_or_default(),
                    "alterId": cfg.meta.alter_id.unwrap_or(0),
                    "security": cfg.meta.encryption.clone().unwrap_or_else(|| "auto".into()),
                    "level": 0,
                }]
            }]
        }),
        Protocol::Trojan => json!({
            "servers": [{
                "address": cfg.host,
                "port": cfg.port,
                "password": cfg.meta.password.clone().unwrap_or_default(),
                "level": 0,
            }]
        }),
        Protocol::Shadowsocks => json!({
            "servers": [{
                "address": cfg.host,
                "port": cfg.port,
                "method": cfg.meta.security_method.clone().unwrap_or_else(|| "aes-256-gcm".into()),
                "password": cfg.meta.password.clone().unwrap_or_default(),
            }]
        }),
    };

    // Mux must never be combined with XTLS Vision (breaks the tunnel).
    let mux_on = opts.mux && !is_vision_flow(cfg);

    json!({
        "tag": "proxy",
        "protocol": protocol_name(cfg.protocol),
        "settings": settings,
        "streamSettings": stream,
        "mux": {
            "enabled": mux_on,
            "concurrency": if mux_on { opts.mux_concurrency } else { -1 },
        },
    })
}

fn protocol_name(p: Protocol) -> &'static str {
    match p {
        Protocol::Vless => "vless",
        Protocol::Vmess => "vmess",
        Protocol::Trojan => "trojan",
        Protocol::Shadowsocks => "shadowsocks",
    }
}

const PRIVATE_IPS: &[&str] = &[
    "127.0.0.0/8",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
    "fc00::/7",
    "fe80::/10",
    "::1/128",
];

/// Build a full Xray client config.
pub fn build_config(
    target: &ProxyTarget,
    ports: CorePorts,
    opts: BuildOpts,
) -> Value {
    let fragment = if opts.fragment.is_some() {
        match target {
            ProxyTarget::Server(cfg) if cfg.security != "none" => opts.fragment.clone(),
            _ => None,
        }
    } else {
        None
    };

    let proxy_out = match target {
        ProxyTarget::Server(cfg) => proxy_outbound(cfg, &opts),
        ProxyTarget::Direct => json!({
            "tag": "proxy",
            "protocol": "freedom",
            "settings": {},
        }),
    };

    let mut rules: Vec<Value> = Vec::new();
    if opts.with_stats {
        rules.push(json!({
            "type": "field",
            "inboundTag": ["api"],
            "outboundTag": "api",
        }));
    }

    if opts.routing_mode == RoutingMode::Rule {
        if opts.bypass_lan {
            rules.push(json!({
                "type": "field",
                "ip": PRIVATE_IPS,
                "outboundTag": "direct",
            }));
        }
        if opts.block_ads {
            rules.push(json!({
                "type": "field",
                "domain": ["geosite:category-ads-all"],
                "outboundTag": "block",
            }));
        }
    }

    let socks_sniff = if opts.sniffing {
        json!({ "enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true })
    } else {
        Value::Null
    };

    let listen = if opts.allow_lan { "0.0.0.0" } else { "127.0.0.1" };

    let mut inbounds: Vec<Value> = vec![
        json!({
            "tag": "socks-in",
            "listen": listen,
            "port": ports.socks,
            "protocol": "socks",
            "settings": { "auth": "noauth", "udp": true },
            "sniffing": socks_sniff,
        }),
    ];
    if ports.http != 0 {
        inbounds.push(json!({
            "tag": "http-in",
            "listen": listen,
            "port": ports.http,
            "protocol": "http",
            "settings": {},
            "sniffing": socks_sniff,
        }));
    }
    if opts.with_stats && ports.api != 0 {
        inbounds.push(json!({
            "tag": "api",
            "listen": "127.0.0.1",
            "port": ports.api,
            "protocol": "dokodemo-door",
            "settings": { "address": "127.0.0.1" }
        }));
    }

    let mut outbounds: Vec<Value> = vec![proxy_out];
    if let Some(frag) = &fragment {
        outbounds.push(json!({
            "tag": "fragment",
            "protocol": "freedom",
            "settings": {
                "fragment": {
                    "packets": frag.packets,
                    "length": frag.length,
                    "interval": frag.interval,
                }
            }
        }));
    }
    outbounds.push(json!({
        "tag": "direct",
        "protocol": "freedom",
        "settings": {},
    }));
    outbounds.push(json!({
        "tag": "block",
        "protocol": "blackhole",
        "settings": {},
    }));

    let mut root = json!({
        "log": { "loglevel": "warning" },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": {
            // AsIs (the NetMod / v2rayN default): domains are never
            // resolved locally for rule matching. Connections sent to
            // the proxy keep their hostname and are resolved by the
            // SERVER — no local DNS query, no dependency on the tunnel
            // relaying UDP DNS, and no "failed to resolve ip" routing
            // deadlocks (IPIfNonMatch forced every domain through a
            // tunneled 1.1.1.1 lookup first, which hard-fails on
            // TCP-only servers). Literal IP targets (192.168.x …)
            // still match the private-bypass rule directly.
            "domainStrategy": "AsIs",
            "rules": rules,
        },
    });

    if opts.with_stats {
        root["stats"] = json!({});
        root["policy"] = json!({
            "levels": { "0": { "statsUserUplink": true, "statsUserDownlink": true } },
            "system": {
                "statsInboundUplink": true,
                "statsInboundDownlink": true,
                "statsOutboundUplink": true,
                "statsOutboundDownlink": true
            }
        });
        root["api"] = json!({ "tag": "api", "services": ["StatsService"] });
    }

    if opts.protect_dns {
        // The first server (1.1.1.1) is reached through the routing rules ->
        // through the tunnel. "localhost" covers anything direct. The proxy
        // server's own hostname resolves via the OS (outbound AsIs), so there
        // is no bootstrap loop.
        root["dns"] = json!({
            "servers": ["1.1.1.1", "localhost"],
        });
    }

    root
}

/// Build a minimal Xray **server** config (used by the integration test to
/// spin a local VLESS server to connect against).
pub fn build_test_server_config(port: u16, uuid: &str) -> Value {
    json!({
        "log": { "loglevel": "warning" },
        "inbounds": [{
            "tag": "vless-in",
            "listen": "127.0.0.1",
            "port": port,
            "protocol": "vless",
            "settings": {
                "clients": [{ "id": uuid }],
                "decryption": "none"
            }
        }],
        "outbounds": [{ "tag": "direct", "protocol": "freedom", "settings": {} }]
    })
}

/// Local VLESS server **with TLS + a flow** (e.g. xtls-rprx-vision) — used by
/// the integration test to prove the client emits the flow correctly, which
/// real-world servers require.
pub fn build_test_server_config_tls(port: u16, uuid: &str, flow: &str, cert: &str, key: &str) -> Value {
    let mut client = json!({ "id": uuid });
    if !flow.is_empty() {
        client["flow"] = json!(flow);
    }
    json!({
        "log": { "loglevel": "warning" },
        "inbounds": [{
            "tag": "vless-in",
            "listen": "127.0.0.1",
            "port": port,
            "protocol": "vless",
            "settings": {
                "clients": [client],
                "decryption": "none"
            },
            "streamSettings": {
                "security": "tls",
                "tlsSettings": {
                    "certificates": [{ "certificateFile": cert, "keyFile": key }]
                }
            }
        }],
        "outbounds": [{ "tag": "direct", "protocol": "freedom", "settings": {} }]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::parse_link;

    fn pandanet_cfg(flow: Option<&str>) -> ServerConfig {
        let link = format!(
            "vless://u@vpn.pandanet.site:443?security=tls&sni=vpn.pandanet.site&type=tcp{}#t",
            flow.map(|f| format!("&flow={}", f)).unwrap_or_default()
        );
        parse_link(&link).unwrap()
    }

    #[test]
    fn config_shape() {
        let cfg = pandanet_cfg(Some("xtls-rprx-vision"));
        let out = build_config(
            &ProxyTarget::Server(cfg),
            CorePorts { socks: 10808, http: 10809, api: 15490 },
            BuildOpts::default(),
        );
        assert_eq!(out["inbounds"][0]["port"], json!(10808));
        assert_eq!(out["inbounds"][1]["port"], json!(10809));
        assert_eq!(out["inbounds"][2]["port"], json!(15490));
        assert_eq!(out["outbounds"][0]["protocol"], json!("vless"));
        assert_eq!(out["outbounds"][0]["streamSettings"]["security"], json!("tls"));
        assert_eq!(
            out["outbounds"][0]["settings"]["vnext"][0]["address"],
            json!("vpn.pandanet.site")
        );
        // api routing rule first
        assert_eq!(out["routing"]["rules"][0]["outboundTag"], json!("api"));
        // private bypass present
        assert_eq!(out["routing"]["rules"][1]["outboundTag"], json!("direct"));
    }

    #[test]
    fn vless_flow_is_emitted() {
        // Regression: flow MUST reach the generated config or Vision servers
        // reject the connection.
        let cfg = pandanet_cfg(Some("xtls-rprx-vision"));
        let out = build_config(
            &ProxyTarget::Server(cfg),
            CorePorts { socks: 10808, http: 10809, api: 15490 },
            BuildOpts::default(),
        );
        assert_eq!(
            out["outbounds"][0]["settings"]["vnext"][0]["users"][0]["flow"],
            json!("xtls-rprx-vision")
        );
    }

    #[test]
    fn vless_flow_none_is_dropped() {
        // Regression (v1.2.2): panels emit flow=none for plain TLS links;
        // Xray rejects a literal "none" flow — it must be omitted.
        let cfg = pandanet_cfg(Some("none"));
        let out = build_config(
            &ProxyTarget::Server(cfg),
            CorePorts { socks: 10808, http: 10809, api: 15490 },
            BuildOpts::default(),
        );
        assert!(
            out["outbounds"][0]["settings"]["vnext"][0]["users"][0]
                .get("flow")
                .is_none(),
            "flow=none must not be emitted"
        );
    }

    #[test]
    fn mux_forced_off_for_vision() {
        let cfg = pandanet_cfg(Some("xtls-rprx-vision"));
        let opts = BuildOpts { mux: true, mux_concurrency: 8, ..Default::default() };
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, opts);
        assert_eq!(out["outbounds"][0]["mux"]["enabled"], json!(false));
        assert_eq!(out["outbounds"][0]["mux"]["concurrency"], json!(-1));
    }

    #[test]
    fn mux_on_for_non_vision() {
        let cfg = pandanet_cfg(None);
        let opts = BuildOpts { mux: true, mux_concurrency: 8, ..Default::default() };
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, opts);
        assert_eq!(out["outbounds"][0]["mux"]["enabled"], json!(true));
        assert_eq!(out["outbounds"][0]["mux"]["concurrency"], json!(8));
    }

    #[test]
    fn fragment_chain() {
        let cfg = pandanet_cfg(None);
        let opts = BuildOpts { fragment: Some(FragmentOpts::default()), ..Default::default() };
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, opts);
        assert_eq!(
            out["outbounds"][0]["streamSettings"]["sockopt"]["dialerProxy"],
            json!("fragment")
        );
        let frag = &out["outbounds"][1];
        assert_eq!(frag["tag"], json!("fragment"));
        assert_eq!(frag["protocol"], json!("freedom"));
        assert_eq!(frag["settings"]["fragment"]["packets"], json!("tlshello"));
    }

    #[test]
    fn global_mode_has_no_lan_bypass() {
        let cfg = pandanet_cfg(None);
        let opts = BuildOpts {
            routing_mode: RoutingMode::Global,
            bypass_lan: true,
            ..Default::default()
        };
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, opts);
        // only the api rule remains
        assert_eq!(out["routing"]["rules"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn block_ads_rule() {
        let cfg = pandanet_cfg(None);
        let opts = BuildOpts { block_ads: true, ..Default::default() };
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, opts);
        let rules = out["routing"]["rules"].as_array().unwrap();
        let last = rules.last().unwrap();
        assert_eq!(last["outboundTag"], json!("block"));
        assert_eq!(last["domain"], json!(["geosite:category-ads-all"]));
    }

    #[test]
    fn allow_lan_binds_wildcard() {
        let cfg = pandanet_cfg(None);
        let opts = BuildOpts { allow_lan: true, ..Default::default() };
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, opts);
        assert_eq!(out["inbounds"][0]["listen"], json!("0.0.0.0"));
        assert_eq!(out["inbounds"][1]["listen"], json!("0.0.0.0"));
        // api stays local-only
        assert_eq!(out["inbounds"][2]["listen"], json!("127.0.0.1"));
    }

    #[test]
    fn lightweight_instance_has_no_stats() {
        let cfg = pandanet_cfg(None);
        let opts = BuildOpts { with_stats: false, ..Default::default() };
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 0, api: 0 }, opts);
        assert!(out.get("stats").is_none());
        assert!(out.get("api").is_none());
        assert_eq!(out["inbounds"].as_array().unwrap().len(), 1);
        // no api routing rule (rule-mode private bypass may remain)
        let rules = out["routing"]["rules"].as_array().unwrap();
        assert!(!rules.iter().any(|r| r["outboundTag"] == json!("api")));
    }

    #[test]
    fn dns_protection_section() {
        let cfg = pandanet_cfg(None);
        let with = BuildOpts::default();
        let out = build_config(&ProxyTarget::Server(cfg.clone()), CorePorts { socks: 1, http: 2, api: 3 }, with);
        assert_eq!(out["dns"]["servers"], json!(["1.1.1.1", "localhost"]));

        let without = BuildOpts { protect_dns: false, ..Default::default() };
        let out2 = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, without);
        assert!(out2.get("dns").is_none());
    }

    #[test]
    fn tcp_fast_open_sockopt() {
        let cfg = pandanet_cfg(None);
        let opts = BuildOpts { tcp_fast_open: true, ..Default::default() };
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, opts);
        assert_eq!(
            out["outbounds"][0]["streamSettings"]["sockopt"]["tcpFastOpen"],
            json!(true)
        );
    }

    #[test]
    fn routing_is_asis_no_local_dns_resolution() {
        // NetMod parity (v1.3): IPIfNonMatch forced every domain through a
        // tunneled DNS lookup before routing, which deadlocks on servers
        // that don't relay UDP. AsIs keeps domains for the remote side.
        let cfg = pandanet_cfg(None);
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, BuildOpts::default());
        assert_eq!(out["routing"]["domainStrategy"], json!("AsIs"));
        // private bypass rule still present for literal IP targets
        let rules = out["routing"]["rules"].as_array().unwrap();
        assert!(rules.iter().any(|r| r["outboundTag"] == json!("direct") && r["ip"].is_array()));
    }

    #[test]
    fn allow_insecure_pins_cert() {
        // Xray v26 removed allowInsecure — skip-verify must become a pin.
        let cfg = pandanet_cfg(None);
        let opts = BuildOpts {
            allow_insecure: true,
            pinned_cert_sha256: Some("aabbccddeeff0011aabbccddeeff0011aabbccddeeff0011aabbccddeeff0011".into()),
            ..Default::default()
        };
        let out = build_config(&ProxyTarget::Server(cfg), CorePorts { socks: 1, http: 2, api: 3 }, opts);
        let tls = &out["outbounds"][0]["streamSettings"]["tlsSettings"];
        assert_eq!(
            tls["pinnedPeerCertSha256"],
            json!("aabbccddeeff0011aabbccddeeff0011aabbccddeeff0011aabbccddeeff0011")
        );
        // the removed field must never be emitted
        assert!(tls.get("allowInsecure").is_none());
    }
}
