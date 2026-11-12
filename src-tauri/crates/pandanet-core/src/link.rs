//! Parse share links: vless:// trojan:// vmess:// ss://
//!
//! Supported params (vless/trojan): type, security, sni, fp, pbk, sid, flow,
//! path, host, serviceName, alpn, encryption, allowInsecure, headerType.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Vless,
    Trojan,
    Vmess,
    Shadowsocks,
}

impl Protocol {
    pub fn label(&self) -> &'static str {
        match self {
            Protocol::Vless => "VLESS",
            Protocol::Trojan => "TROJAN",
            Protocol::Vmess => "VMESS",
            Protocol::Shadowsocks => "SHADOWSOCKS",
        }
    }
}

/// Raw proxy details kept so we can generate a fully-faithful Xray outbound.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProxyMeta {
    pub uuid: Option<String>,
    pub password: Option<String>,
    pub flow: Option<String>,
    pub fingerprint: Option<String>,
    pub public_key: Option<String>,
    pub short_id: Option<String>,
    pub alpn: Option<String>,
    pub path: Option<String>,
    pub host_header: Option<String>,
    pub service_name: Option<String>,
    pub encryption: Option<String>,
    pub alter_id: Option<u32>,
    pub security_method: Option<String>,
    pub allow_insecure: bool,
    pub header_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    /// tcp | ws | grpc | http
    pub network: String,
    /// tls | reality | none
    pub security: String,
    #[serde(default)]
    pub sni: Option<String>,
    #[serde(default)]
    pub meta: ProxyMeta,
    pub added_at: u64,
    #[serde(default)]
    pub latency_ms: Option<u64>,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn new_id() -> String {
    Uuid::new_v4().simple().to_string()[..12].to_string()
}

fn pct_decode(s: &str) -> String {
    percent_encoding::percent_decode_str(s).decode_utf8_lossy().into_owned()
}

/// Percent-decode every value in a query string.
fn parse_query(query: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let mut it = pair.splitn(2, '=');
        let k = pct_decode(it.next().unwrap_or(""));
        let v = it.next().unwrap_or("");
        if !k.is_empty() {
            out.push((k, pct_decode(v)));
        }
    }
    out
}

fn get_param<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Extract credentials@host:port from the authority part.
/// Handles IPv6 hosts in brackets: [::1]:443
/// The authority ends at the first '/': links like
/// `vless://uuid@host:443/?type=tcp` (standard URI form, emitted by
/// 3x-ui, netmod and most panels) carry a path part we must ignore.
fn parse_authority(auth: &str) -> Option<(String, String, u16)> {
    // cut any path component: authority ends at the first '/'
    let auth = match auth.find('/') {
        Some(i) => &auth[..i],
        None => auth,
    };
    let auth = auth.trim();
    // credentials
    let (userinfo, hostport) = match auth.rfind('@') {
        Some(i) => (&auth[..i], &auth[i + 1..]),
        None => ("", auth),
    };
    let (host, port) = if let Some(rest) = hostport.strip_prefix('[') {
        let end = rest.find(']')?;
        let h = &rest[..end];
        let after = &rest[end + 1..];
        let p = after.strip_prefix(':')?;
        (h.to_string(), p.to_string())
    } else {
        let i = hostport.rfind(':')?;
        (hostport[..i].to_string(), hostport[i + 1..].to_string())
    };
    let port: u16 = port.trim().parse().ok()?;
    if host.is_empty() {
        return None;
    }
    Some((pct_decode(userinfo), host, port))
}

fn common_stream_meta(params: &[(String, String)], host: &str) -> (String, String, Option<String>, ProxyMeta) {
    let network = get_param(params, "type")
        .or_else(|| get_param(params, "network"))
        .unwrap_or("tcp")
        .to_lowercase();
    let network = if network == "h2" { "http".to_string() } else { network };

    let security = match get_param(params, "security").unwrap_or("").to_lowercase().as_str() {
        "tls" => "tls",
        "reality" => "reality",
        _ => "none",
    }
    .to_string();

    let sni = get_param(params, "sni")
        .or_else(|| get_param(params, "peer"))
        .map(|s| s.to_string())
        .or_else(|| (security != "none").then(|| host.to_string()));

    let meta = ProxyMeta {
        fingerprint: get_param(params, "fp").map(|s| s.to_string()),
        public_key: get_param(params, "pbk").map(|s| s.to_string()),
        short_id: get_param(params, "sid").map(|s| s.to_string()),
        alpn: get_param(params, "alpn").map(|s| s.to_string()),
        path: get_param(params, "path").map(|s| s.to_string()),
        host_header: get_param(params, "host").map(|s| s.to_string()),
        service_name: get_param(params, "serviceName").map(|s| s.to_string()),
        allow_insecure: matches!(
            get_param(params, "allowInsecure").unwrap_or(""),
            "1" | "true"
        ),
        header_type: get_param(params, "headerType").map(|s| s.to_string()),
        ..Default::default()
    };

    (network, security, sni, meta)
}

fn parse_vless(rest: &str, name: String) -> Option<ServerConfig> {
    let (body, _) = split_frag(rest);
    let (auth, query) = split_query(&body);
    let (userinfo, host, port) = parse_authority(&auth)?;
    let params = parse_query(&query);
    let (network, security, sni, mut meta) = common_stream_meta(&params, &host);
    meta.uuid = Some(userinfo);
    meta.flow = get_param(&params, "flow").map(|s| s.to_string());
    meta.encryption = Some(get_param(&params, "encryption").unwrap_or("none").to_string());

    Some(ServerConfig {
        id: new_id(),
        name,
        protocol: Protocol::Vless,
        host,
        port,
        network,
        security,
        sni,
        meta,
        added_at: now_ms(),
        latency_ms: None,
    })
}

fn parse_trojan(rest: &str, name: String) -> Option<ServerConfig> {
    let (body, _) = split_frag(rest);
    let (auth, query) = split_query(&body);
    let (userinfo, host, port) = parse_authority(&auth)?;
    let params = parse_query(&query);
    let (network, security, sni, mut meta) = common_stream_meta(&params, &host);
    meta.password = Some(userinfo);

    Some(ServerConfig {
        id: new_id(),
        name,
        protocol: Protocol::Trojan,
        host,
        port,
        network,
        security,
        sni,
        meta,
        added_at: now_ms(),
        latency_ms: None,
    })
}

fn parse_vmess(rest: &str, name_fallback: String) -> Option<ServerConfig> {
    use base64::Engine;
    // vmess://<base64 json>
    let cleaned: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(cleaned.trim_end_matches('#'))
        .or_else(|_| {
            base64::engine::general_purpose::URL_SAFE
                .decode(cleaned.trim_end_matches('#'))
        })
        .ok()?;
    let txt = String::from_utf8_lossy(&bytes);
    let v: serde_json::Value = serde_json::from_str(&txt).ok()?;

    let host = v.get("add")?.as_str()?.to_string();
    let port = v.get("port")?.as_str().and_then(|p| p.parse().ok()).or_else(|| v.get("port")?.as_u64())? as u16;
    let uuid = v.get("id")?.as_str()?.to_string();
    let name = v
        .get("ps")
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or(name_fallback);

    let network = v
        .get("net")
        .and_then(|s| s.as_str())
        .unwrap_or("tcp")
        .to_lowercase();
    let network = if network == "h2" { "http".to_string() } else { network };
    let tls = v.get("tls").and_then(|s| s.as_str()).unwrap_or("");
    let security = if tls == "tls" { "tls".to_string() } else { "none".to_string() };
    let sni = v
        .get("sni")
        .and_then(|s| s.as_str())
        .map(|s| s.to_string())
        .or_else(|| (security == "tls").then(|| host.clone()));

    let meta = ProxyMeta {
        uuid: Some(uuid),
        alter_id: v.get("aid").and_then(|a| a.as_str()).and_then(|s| s.parse().ok()),
        encryption: v.get("scy").and_then(|s| s.as_str()).map(|s| s.to_string()),
        path: v.get("path").and_then(|s| s.as_str()).map(|s| s.to_string()),
        host_header: v.get("host").and_then(|s| s.as_str()).map(|s| s.to_string()),
        service_name: v.get("path").and_then(|s| s.as_str()).map(|s| s.to_string()),
        ..Default::default()
    };

    Some(ServerConfig {
        id: new_id(),
        name,
        protocol: Protocol::Vmess,
        host,
        port,
        network,
        security,
        sni,
        meta,
        added_at: now_ms(),
        latency_ms: None,
    })
}

fn parse_ss(rest: &str, name: String) -> Option<ServerConfig> {
    use base64::Engine;
    // ss://base64(method:password)@host:port#name  (SIP002)
    // ss://base64(method:password@host:port)#name   (legacy)
    let (body, _) = split_frag(rest);
    let (auth, query) = split_query(&body);

    let try_sip002 = || -> Option<ServerConfig> {
        let (userinfo, host, port) = parse_authority(&auth)?;
        let decoded = base64::engine::general_purpose::URL_SAFE
            .decode(&userinfo)
            .or_else(|_| base64::engine::general_purpose::STANDARD.decode(&userinfo))
            .ok()?;
        let s = String::from_utf8_lossy(&decoded);
        let (method, pass) = s.split_once(':')?;
        Some(ServerConfig {
            id: new_id(),
            name: name.clone(),
            protocol: Protocol::Shadowsocks,
            host,
            port,
            network: "tcp".into(),
            security: "none".into(),
            sni: None,
            meta: ProxyMeta {
                security_method: Some(method.to_string()),
                password: Some(pass.to_string()),
                ..Default::default()
            },
            added_at: now_ms(),
            latency_ms: None,
        })
    };

    let try_legacy = || -> Option<ServerConfig> {
        let decoded = base64::engine::general_purpose::URL_SAFE
            .decode(&auth)
            .or_else(|_| base64::engine::general_purpose::STANDARD.decode(&auth))
            .ok()?;
        let s = String::from_utf8_lossy(&decoded);
        let (methodpass, hostport) = s.rsplit_once('@')?;
        let (method, pass) = methodpass.split_once(':')?;
        let (userinfo, host, port) = parse_authority(hostport)?;
        let _ = userinfo;
        Some(ServerConfig {
            id: new_id(),
            name: name.clone(),
            protocol: Protocol::Shadowsocks,
            host,
            port,
            network: "tcp".into(),
            security: "none".into(),
            sni: None,
            meta: ProxyMeta {
                security_method: Some(method.to_string()),
                password: Some(pass.to_string()),
                ..Default::default()
            },
            added_at: now_ms(),
            latency_ms: None,
        })
    };

    let cfg = if !query.is_empty() || auth.contains('@') {
        try_sip002().or_else(try_legacy)
    } else {
        try_legacy().or_else(try_sip002)
    };
    cfg
}

/// Split "#fragment" off the end of a link body.
fn split_frag(s: &str) -> (String, Option<String>) {
    match s.find('#') {
        Some(i) => (s[..i].to_string(), Some(pct_decode(&s[i + 1..]))),
        None => (s.to_string(), None),
    }
}

/// Split "?query" off the end.
fn split_query(s: &str) -> (String, String) {
    match s.find('?') {
        Some(i) => (s[..i].to_string(), s[i + 1..].to_string()),
        None => (s.to_string(), String::new()),
    }
}

/// Parse a single share link. Returns None for unknown/invalid links.
pub fn parse_link(link: &str) -> Option<ServerConfig> {
    let link = link.trim();
    let lower = link.to_lowercase();
    let (scheme, rest) = link.split_once("://")?;

    let rest = rest.to_string();
    let name = split_frag(&rest).1.unwrap_or_else(|| format!("{} server", scheme.to_uppercase()));

    match scheme.to_lowercase().as_str() {
        "vless" => parse_vless(&rest, name),
        "trojan" => parse_trojan(&rest, name),
        "vmess" => parse_vmess(&rest, name),
        "ss" => parse_ss(&rest, name),
        _ => {
            let _ = lower;
            None
        }
    }
}

/// Parse a blob of text: every line that looks like a share link.
///
/// Links copied from chat apps / notes are often hard-wrapped mid-param
/// (one link split over two lines). A continuation line — no share-link
/// scheme, no whitespace, no "://" — is joined back onto the previous
/// link line so the wrapped link imports intact (name and all).
pub fn parse_links(text: &str) -> Vec<ServerConfig> {
    const SCHEMES: [&str; 4] = ["vless://", "trojan://", "vmess://", "ss://"];

    // strip zero-width chars / BOM that survive some copy-paste paths
    let text: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}'))
        .collect();

    let mut links: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_lowercase();
        if SCHEMES.iter().any(|s| lower.starts_with(s)) {
            links.push(line.to_string());
        } else if let Some(last) = links.last_mut() {
            // continuation of a hard-wrapped link: a URL fragment never
            // contains spaces and never a second scheme
            if !line.contains(' ') && !line.contains("://") {
                last.push_str(line);
            }
        }
    }
    links.iter().filter_map(|l| parse_link(l)).collect()
}

/// Two configs are duplicates if they point at the same endpoint with the
/// same credentials.
pub fn is_duplicate(a: &ServerConfig, b: &ServerConfig) -> bool {
    a.protocol == b.protocol
        && a.host == b.host
        && a.port == b.port
        && a.meta.uuid == b.meta.uuid
        && a.meta.password == b.meta.password
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_vless_tls() {
        let c = parse_link(
            "vless://0f12aaaa-bbbb-cccc-dddd-eeeeffff1111@vpn.pandanet.site:443?encryption=none&security=tls&sni=vpn.pandanet.site&type=tcp&flow=xtls-rprx-vision#PandaNet%20Main%20(TCP)",
        )
        .unwrap();
        assert_eq!(c.protocol, Protocol::Vless);
        assert_eq!(c.host, "vpn.pandanet.site");
        assert_eq!(c.port, 443);
        assert_eq!(c.network, "tcp");
        assert_eq!(c.security, "tls");
        assert_eq!(c.sni.as_deref(), Some("vpn.pandanet.site"));
        assert_eq!(c.meta.uuid.as_deref(), Some("0f12aaaa-bbbb-cccc-dddd-eeeeffff1111"));
        assert_eq!(c.meta.flow.as_deref(), Some("xtls-rprx-vision"));
        assert_eq!(c.name, "PandaNet Main (TCP)");
    }

    #[test]
    fn parse_vless_reality() {
        let c = parse_link(
            "vless://uuid-1@1.2.3.4:443?security=reality&pbk=PUBLICKEY&sid=ab12&fp=chrome&type=tcp#Reality%20Node",
        )
        .unwrap();
        assert_eq!(c.security, "reality");
        assert_eq!(c.meta.public_key.as_deref(), Some("PUBLICKEY"));
        assert_eq!(c.meta.short_id.as_deref(), Some("ab12"));
        assert_eq!(c.meta.fingerprint.as_deref(), Some("chrome"));
    }

    #[test]
    fn parse_trojan() {
        let c = parse_link("trojan://S3cretPass@vpn.pandanet.site:8443?security=tls&type=tcp&sni=vpn.pandanet.site#PandaNet%20Trojan").unwrap();
        assert_eq!(c.protocol, Protocol::Trojan);
        assert_eq!(c.port, 8443);
        assert_eq!(c.meta.password.as_deref(), Some("S3cretPass"));
        assert_eq!(c.security, "tls");
    }

    #[test]
    fn parse_vmess() {
        use base64::Engine;
        let json = r#"{"v":"2","ps":"Tokyo Node","add":"1.2.3.4","port":"443","id":"abcd-1234","aid":"0","scy":"auto","net":"ws","type":"none","host":"example.com","path":"/ws","tls":"tls","sni":"example.com"}"#;
        let b64 = base64::engine::general_purpose::STANDARD.encode(json);
        let c = parse_link(&format!("vmess://{}", b64)).unwrap();
        assert_eq!(c.protocol, Protocol::Vmess);
        assert_eq!(c.name, "Tokyo Node");
        assert_eq!(c.host, "1.2.3.4");
        assert_eq!(c.port, 443);
        assert_eq!(c.network, "ws");
        assert_eq!(c.security, "tls");
        assert_eq!(c.meta.path.as_deref(), Some("/ws"));
        assert_eq!(c.meta.alter_id, Some(0));
    }

    #[test]
    fn parse_ss_sip002() {
        use base64::Engine;
        let userinfo = base64::engine::general_purpose::URL_SAFE.encode("aes-256-gcm:testpass");
        let c = parse_link(&format!("ss://{}@5.6.7.8:8388#SS%20Node", userinfo)).unwrap();
        assert_eq!(c.protocol, Protocol::Shadowsocks);
        assert_eq!(c.host, "5.6.7.8");
        assert_eq!(c.port, 8388);
        assert_eq!(c.meta.security_method.as_deref(), Some("aes-256-gcm"));
        assert_eq!(c.meta.password.as_deref(), Some("testpass"));
    }

    #[test]
    fn ipv6_host() {
        let c = parse_link("vless://uuid@[2001:db8::1]:443?security=tls&type=tcp#v6").unwrap();
        assert_eq!(c.host, "2001:db8::1");
        assert_eq!(c.port, 443);
    }

    #[test]
    fn multi_line() {
        let text = "vless://u1@h1.com:443?security=tls&type=tcp#a\ntrojan://p@h2.com:443#b\nnot a link\nhttps://example.com";
        let out = parse_links(text);
        assert_eq!(out.len(), 2);
    }

    // ---------------------------------------------------------------
    // v1.2.2 regressions: real-world links from 3x-ui / netmod panels
    // ---------------------------------------------------------------

    /// The bug that broke the user's import: `host:443/?query` — a path
    /// slash between port and query. Standard URI form; netmod/V2Box
    /// accept it. The old parser fed "443/" into u16::parse and failed,
    /// rejecting the link with "No valid links found".
    #[test]
    fn vless_uri_form_with_path_slash() {
        let c = parse_link(
            "vless://083ebc2a-0f2d-4fc1-8ce9-9e26a3a7b70b@104.64.213.182:443/?encryption=none&flow=none&security=tls&sni=www.microsoft.com&type=tcp&headerType=#Panda-Main",
        )
        .unwrap();
        assert_eq!(c.host, "104.64.213.182");
        assert_eq!(c.port, 443);
        assert_eq!(c.security, "tls");
        assert_eq!(c.sni.as_deref(), Some("www.microsoft.com"));
        assert_eq!(c.network, "tcp");
        assert_eq!(c.name, "Panda-Main");
        // flow=none must parse but must NOT be emitted into xray config
        assert_eq!(c.meta.flow.as_deref(), Some("none"));
    }

    /// Same URI form for trojan links and an explicit path segment.
    #[test]
    fn trojan_uri_form_with_path() {
        let c = parse_link(
            "trojan://pass123@example.com:443/trojan?security=tls&sni=example.com&type=tcp#TJ",
        )
        .unwrap();
        assert_eq!(c.host, "example.com");
        assert_eq!(c.port, 443);
        assert_eq!(c.meta.password.as_deref(), Some("pass123"));
        assert_eq!(c.security, "tls");
    }

    /// ws transport with a path, in URI form.
    #[test]
    fn vless_ws_uri_form() {
        let c = parse_link(
            "vless://u-id@cdn.example.com:443/wspath?encryption=none&security=tls&sni=cdn.example.com&type=ws&host=cdn.example.com&path=%2Fwspath#WS",
        )
        .unwrap();
        assert_eq!(c.network, "ws");
        assert_eq!(c.meta.path.as_deref(), Some("/wspath"));
        assert_eq!(c.host, "cdn.example.com");
    }

    /// Whitespace / CR around pasted links must not break the line filter.
    #[test]
    fn pasted_text_with_whitespace() {
        let text = "\r\n  vless://u@h.com:443?security=tls&type=tcp#x  \r\n";
        let out = parse_links(text);
        assert_eq!(out.len(), 1);
    }
}
