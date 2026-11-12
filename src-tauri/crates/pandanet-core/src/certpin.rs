//! TLS certificate pinning support.
//!
//! Xray-core v26 REMOVED `allowInsecure` — the replacement is
//! `pinnedPeerCertSha256` (hex SHA-256 of the server's certificate).
//! When the user enables "skip certificate verification" (e.g. a
//! self-signed server), PandaNet fetches the server's leaf certificate
//! once and pins its fingerprint — safer than blind trust, and the only
//! way that works on modern Xray cores.

use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// Connect to `host:port` with TLS (accepting ANY certificate), and return
/// the SHA-256 hex fingerprint of the leaf certificate.
pub fn fetch_fingerprint(host: &str, port: u16, timeout: Duration) -> io::Result<String> {
    let connector = native_tls::TlsConnector::builder()
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .build()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("tls connector: {}", e)))?;

    let addr = format!("{}:{}", host, port);
    let addrs: Vec<_> = addr.to_socket_addrs()?.collect();
    if addrs.is_empty() {
        return Err(io::Error::new(io::ErrorKind::Other, "host did not resolve"));
    }

    let mut last_err: Option<io::Error> = None;
    let mut tls_stream: Option<native_tls::TlsStream<TcpStream>> = None;
    for a in addrs {
        match TcpStream::connect_timeout(&a, timeout) {
            Ok(tcp) => {
                let _ = tcp.set_read_timeout(Some(timeout));
                let _ = tcp.set_write_timeout(Some(timeout));
                match connector.connect(host, tcp) {
                    Ok(s) => {
                        tls_stream = Some(s);
                        break;
                    }
                    Err(e) => {
                        last_err =
                            Some(io::Error::new(io::ErrorKind::Other, format!("tls handshake: {}", e)))
                    }
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    let stream = tls_stream
        .ok_or_else(|| last_err.unwrap_or_else(|| io::Error::new(io::ErrorKind::Other, "could not reach server")))?;

    let cert = stream
        .peer_certificate()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("read certificate: {}", e)))?
        .ok_or_else(|| io::Error::new(io::ErrorKind::Other, "server sent no certificate"))?;

    let der = cert
        .to_der()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("cert encode: {}", e)))?;
    let hash = Sha256::digest(&der);
    Ok(hex::encode(hash))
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
}

/// Prepare `opts` for skip-verify mode: when the link or the settings ask
/// for insecure TLS, fetch the server certificate and pin it (Xray v26
/// removed `allowInsecure`, pinning is the supported replacement).
pub fn pin_opts(cfg: &crate::link::ServerConfig, opts: &mut crate::xrayconf::BuildOpts) -> Result<(), String> {
    let needs_pin = cfg.meta.allow_insecure || opts.allow_insecure;
    if !needs_pin || cfg.security != "tls" || opts.pinned_cert_sha256.is_some() {
        return Ok(());
    }
    let sni = cfg.sni.clone().unwrap_or_else(|| cfg.host.clone());
    let fp = fetch_fingerprint(&sni, cfg.port, Duration::from_secs(8)).map_err(|e| {
        format!(
            "Skip-verify needs the server certificate fingerprint (Xray v26 removed allowInsecure), but it could not be fetched from {}:{} — {}",
            sni, cfg.port, e
        )
    })?;
    opts.pinned_cert_sha256 = Some(fp);
    Ok(())
}
