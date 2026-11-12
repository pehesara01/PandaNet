//! TLS certificate pinning support.
//!
//! Xray-core v26 REMOVED `allowInsecure` (verified against the real
//! binary: the config is rejected with "The feature \"allowInsecure\"
//! has been removed and migrated to \"pinnedPeerCertSha256\"(pcs) and
//! \"verifyPeerCertByName\"(vcn)"). The supported replacement is
//! `pinnedPeerCertSha256` — the hex SHA-256 of the server's leaf
//! certificate DER.
//!
//! `prepare_tls_mode` gives NetMod-like "it just works" behaviour:
//!
//! 1. If the link / settings explicitly ask for skip-verify, fetch the
//!    server's certificate and pin it (the only way modern Xray cores
//!    can skip verification at all).
//! 2. Otherwise probe the server once with STRICT verification:
//!    - valid certificate  -> stay strict (most secure, nothing emitted)
//!    - invalid/self-signed/mismatched (very common for SNI-spoof
//!      "free net" configs where sni=www.microsoft.com points at a
//!      server with a different certificate) -> fetch the real leaf
//!      certificate from the server and pin it, so the connection
//!      succeeds exactly like NetMod with "allow insecure" enabled.
//! 3. If the server is simply unreachable, stay strict and let Xray
//!    surface the connection error (pinning cannot help there).
//!
//! The fingerprint is ALWAYS fetched from the real server
//! (`cfg.host:cfg.port`) with the link's SNI as the TLS server name —
//! never from the SNI hostname itself (which for domain-fronted links
//! would be a completely different machine).

use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::link::ServerConfig;
use crate::xrayconf::BuildOpts;

/// `host:port` with IPv6 bracket handling.
fn host_port(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{}]:{}", host, port)
    } else {
        format!("{}:{}", host, port)
    }
}

/// Result of probing a server's TLS endpoint.
pub struct ProbeOutcome {
    /// Strict (verified) handshake succeeded.
    pub strict_ok: bool,
    /// SHA-256 hex of the leaf certificate DER.
    pub fingerprint: String,
}

/// Connect to `cfg.host:cfg.port` presenting `server_name` as SNI and run
/// a TLS handshake. First attempt is strict; if certificate verification
/// fails, retry accepting any certificate. Either way the leaf
/// certificate fingerprint of the REAL server is returned.
fn probe(cfg: &ServerConfig, server_name: &str, timeout: Duration) -> io::Result<ProbeOutcome> {
    let addrs: Vec<_> = host_port(&cfg.host, cfg.port)
        .to_socket_addrs()?
        .collect();
    if addrs.is_empty() {
        return Err(io::Error::new(io::ErrorKind::Other, "host did not resolve"));
    }

    let strict = native_tls::TlsConnector::new()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("tls connector: {}", e)))?;
    let lax = native_tls::TlsConnector::builder()
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .build()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("tls connector: {}", e)))?;

    let connect_tcp = |a: &std::net::SocketAddr| -> io::Result<TcpStream> {
        let tcp = TcpStream::connect_timeout(a, timeout)?;
        let _ = tcp.set_read_timeout(Some(timeout));
        let _ = tcp.set_write_timeout(Some(timeout));
        Ok(tcp)
    };

    let mut last_err: Option<io::Error> = None;
    for a in addrs {
        // 1. strict attempt — keep the stream only if it succeeds
        match connect_tcp(&a).and_then(|tcp| {
            strict
                .connect(server_name, tcp)
                .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("tls: {}", e)))
        }) {
            Ok(tls) => {
                if let Ok(Some(cert)) = tls.peer_certificate() {
                    if let Ok(der) = cert.to_der() {
                        return Ok(ProbeOutcome {
                            strict_ok: true,
                            fingerprint: hex::encode(Sha256::digest(&der)),
                        });
                    }
                }
                // unreadable peer cert (shouldn't happen) — fall through
            }
            // strict verification failed — fall through to the lax attempt
            Err(_) => {}
        }

        // 2. lax attempt on a fresh stream — gets us the leaf cert even
        //    when verification would fail (self-signed / mismatched SNI)
        match connect_tcp(&a).and_then(|tcp| {
            lax.connect(server_name, tcp)
                .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("tls: {}", e)))
        }) {
            Ok(tls) => {
                let cert = tls
                    .peer_certificate()
                    .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("read certificate: {}", e)))?
                    .ok_or_else(|| io::Error::new(io::ErrorKind::Other, "server sent no certificate"))?;
                let der = cert
                    .to_der()
                    .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("cert encode: {}", e)))?;
                return Ok(ProbeOutcome { strict_ok: false, fingerprint: hex::encode(Sha256::digest(&der)) });
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::new(io::ErrorKind::Other, "could not reach server")))
}

/// Fetch the leaf certificate fingerprint from the server, accepting ANY
/// certificate (used when skip-verify is explicitly requested).
pub fn fetch_fingerprint(cfg: &ServerConfig, timeout: Duration) -> io::Result<String> {
    let server_name = cfg.sni.clone().unwrap_or_else(|| cfg.host.clone());
    probe(cfg, &server_name, timeout).map(|o| o.fingerprint)
}

/// Decide the TLS verification mode for a connection and update `opts`:
/// strict when possible, auto-pinned when the certificate would fail
/// verification (NetMod "allow insecure" parity). Best effort — never
/// fails: if the server cannot be probed, the strict default is kept and
/// Xray reports the real connection error.
pub fn prepare_tls_mode(cfg: &ServerConfig, opts: &mut BuildOpts) {
    if cfg.security != "tls" || opts.pinned_cert_sha256.is_some() {
        return;
    }
    let server_name = cfg.sni.clone().unwrap_or_else(|| cfg.host.clone());
    let explicit_skip = cfg.meta.allow_insecure || opts.allow_insecure;

    let outcome = probe(cfg, &server_name, Duration::from_secs(6));
    match outcome {
        Ok(o) => {
            if explicit_skip || !o.strict_ok {
                // explicit skip-verify, or the cert would fail strict
                // verification -> pin the real server certificate
                opts.pinned_cert_sha256 = Some(o.fingerprint);
            }
            // strict_ok && !explicit_skip -> stay strict (most secure)
        }
        Err(_) => {
            // unreachable — keep strict, xray reports it
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_format() {
        // sanity: hex, 64 chars
        let h = hex::encode(Sha256::digest(b"hello"));
        assert_eq!(h.len(), 64);
        assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn host_port_ipv6() {
        assert_eq!(host_port("2001:db8::1", 443), "[2001:db8::1]:443");
        assert_eq!(host_port("1.2.3.4", 443), "1.2.3.4:443");
        assert_eq!(host_port("[2001:db8::1]", 443), "[2001:db8::1]:443");
    }

    #[test]
    fn prepare_skips_non_tls_and_existing_pin() {
        let mut cfg = crate::link::parse_link("vless://u@1.2.3.4:443?security=none&type=tcp#x").unwrap();
        let mut opts = BuildOpts::default();
        prepare_tls_mode(&cfg, &mut opts);
        assert!(opts.pinned_cert_sha256.is_none());

        cfg = crate::link::parse_link("vless://u@1.2.3.4:443?security=tls&type=tcp#x").unwrap();
        let mut opts = BuildOpts {
            pinned_cert_sha256: Some("abc".into()),
            ..Default::default()
        };
        prepare_tls_mode(&cfg, &mut opts);
        assert_eq!(opts.pinned_cert_sha256.as_deref(), Some("abc"));
    }

    #[test]
    fn prepare_unreachable_server_stays_strict() {
        // 203.0.113.x is TEST-NET-3 — guaranteed unroutable; the probe
        // must simply give up without panicking and keep strict mode.
        let cfg = crate::link::parse_link("vless://u@203.0.113.1:443?security=tls&sni=example.com&type=tcp#x").unwrap();
        let mut opts = BuildOpts::default();
        prepare_tls_mode(&cfg, &mut opts);
        assert!(opts.pinned_cert_sha256.is_none(), "unreachable server must not produce a pin");
    }
}
