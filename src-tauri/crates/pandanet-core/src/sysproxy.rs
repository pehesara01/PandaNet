//! System proxy control.
//!
//! Windows: per-user Internet Settings registry + WinInet refresh broadcast.
//! Linux: GNOME gsettings (manual mode / none).
//! macOS: networksetup for the primary service (best effort).

#[cfg(windows)]
mod imp {
    use std::io;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    use winreg::RegKey;

    const INTERNET_SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    // InternetSetOption flags
    const INTERNET_OPTION_SETTINGS_CHANGED: u32 = 39;
    const INTERNET_OPTION_REFRESH: u32 = 37;

    #[link(name = "wininet")]
    extern "system" {
        fn InternetSetOptionW(hInternet: *mut core::ffi::c_void, dwOption: u32, lpBuffer: *mut core::ffi::c_void, dwBufferLength: u32) -> i32;
    }

    fn notify_wininet() {
        unsafe {
            InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_SETTINGS_CHANGED, std::ptr::null_mut(), 0);
            InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_REFRESH, std::ptr::null_mut(), 0);
        }
    }

    /// Snapshot of previous proxy state so we can restore on disconnect.
    #[derive(Debug, Clone)]
    pub struct ProxyBackup {
        pub enable: bool,
        pub server: String,
        pub override_list: String,
    }

    pub fn backup() -> io::Result<ProxyBackup> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu.open_subkey_with_flags(INTERNET_SETTINGS, KEY_QUERY_VALUE)?;
        Ok(ProxyBackup {
            enable: key.get_value::<u32, _>("ProxyEnable").unwrap_or(0) == 1,
            server: key.get_value::<String, _>("ProxyServer").unwrap_or_default(),
            override_list: key.get_value::<String, _>("ProxyOverride").unwrap_or_default(),
        })
    }

    pub fn set(host: &str, port: u16) -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu.open_subkey_with_flags(INTERNET_SETTINGS, KEY_SET_VALUE)?;
        key.set_value("ProxyEnable", &1u32)?;
        key.set_value("ProxyServer", &format!("{}:{}", host, port))?;
        key.set_value(
            "ProxyOverride",
            &"localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>",
        )?;
        notify_wininet();
        Ok(())
    }

    pub fn restore(backup: &ProxyBackup) -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu.open_subkey_with_flags(INTERNET_SETTINGS, KEY_SET_VALUE)?;
        key.set_value("ProxyEnable", &u32::from(backup.enable))?;
        if backup.enable {
            if !backup.server.is_empty() {
                key.set_value("ProxyServer", &backup.server)?;
            }
            if !backup.override_list.is_empty() {
                key.set_value("ProxyOverride", &backup.override_list)?;
            }
        }
        notify_wininet();
        Ok(())
    }

    pub fn clear() -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu.open_subkey_with_flags(INTERNET_SETTINGS, KEY_SET_VALUE)?;
        key.set_value("ProxyEnable", &0u32)?;
        notify_wininet();
        Ok(())
    }

    /// Current registry proxy server string ("" when proxy disabled).
    pub fn current_server() -> String {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(INTERNET_SETTINGS, KEY_QUERY_VALUE)
            .ok();
        match key {
            Some(k) => k
                .get_value::<String, _>("ProxyServer")
                .unwrap_or_default(),
            None => String::new(),
        }
    }

    /// True when the registry proxy is currently enabled.
    pub fn is_enabled() -> bool {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(INTERNET_SETTINGS, KEY_QUERY_VALUE)
            .ok();
        match key {
            Some(k) => k.get_value::<u32, _>("ProxyEnable").unwrap_or(0) == 1,
            None => false,
        }
    }
}

#[cfg(windows)]
pub use imp::{backup, clear, current_server, is_enabled, restore, set, ProxyBackup};

#[cfg(not(windows))]
mod imp {
    use std::io;
    use std::process::Command;

    fn gsettings(args: &[&str]) -> io::Result<()> {
        let status = Command::new("gsettings").args(args).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::new(io::ErrorKind::Other, "gsettings failed"))
        }
    }

    pub struct ProxyBackup;

    pub fn backup() -> io::Result<ProxyBackup> {
        Ok(ProxyBackup)
    }

    pub fn set(_host: &str, port: u16) -> io::Result<()> {
        let port = port.to_string();
        gsettings(&["set", "org.gnome.system.proxy", "mode", "manual"]).ok();
        gsettings(&["set", "org.gnome.system.proxy.ftp", "host", "127.0.0.1"]).ok();
        gsettings(&["set", "org.gnome.system.proxy.http", "host", "127.0.0.1"]).ok();
        gsettings(&["set", "org.gnome.system.proxy.https", "host", "127.0.0.1"]).ok();
        gsettings(&["set", "org.gnome.system.proxy.socks", "host", "127.0.0.1"]).ok();
        gsettings(&["set", "org.gnome.system.proxy.http", "port", &port]).ok();
        gsettings(&["set", "org.gnome.system.proxy.https", "port", &port]).ok();
        gsettings(&["set", "org.gnome.system.proxy.ignore-hosts", "['localhost', '127.0.0.0/8', '::1', '10.0.0.0/8', '172.16.0.0/12', '192.168.0.0/16']"]).ok();
        Ok(())
    }

    pub fn restore(_b: &ProxyBackup) -> io::Result<()> {
        gsettings(&["set", "org.gnome.system.proxy", "mode", "none"]).ok();
        Ok(())
    }

    pub fn clear() -> io::Result<()> {
        gsettings(&["set", "org.gnome.system.proxy", "mode", "none"]).ok();
        Ok(())
    }
}

#[cfg(not(windows))]
pub use imp::{backup, clear, restore, set, ProxyBackup};

// ---------------------------------------------------------------------
// Stale-proxy detection (cross-platform pure logic, registry access on
// Windows). A "stale" proxy is one that points at THIS machine
// (127.x / localhost) while nothing is actually listening on that port
// any more — the classic "VPN crashed, now the whole internet is
// ERR_CONNECTION_REFUSED" state.
// ---------------------------------------------------------------------

/// Parse a WinINET `ProxyServer` value into `(host, port)`.
/// Handles both `host:port` and the per-protocol
/// `http=host:port;https=host:port;...` form (first entry wins).
pub fn parse_proxy_server(server: &str) -> Option<(String, u16)> {
    let first = server
        .split(';')
        .map(str::trim)
        .find(|s| !s.is_empty())?;
    // strip a possible "http=" prefix
    let entry = match first.split_once('=') {
        Some((proto, rest)) if !proto.is_empty() && !rest.is_empty() => rest,
        _ => first,
    };
    // IPv6 [::1]:port form
    if let Some(close) = entry.rfind(']') {
        let host = &entry[1..close];
        let port = entry.get(close + 1..)?.strip_prefix(':')?;
        return Some((host.to_string(), port.parse().ok()?));
    }
    let (host, port) = entry.rsplit_once(':')?;
    if host.is_empty() || port.is_empty() {
        return None;
    }
    Some((host.to_string(), port.parse().ok()?))
}

/// True for loopback addresses Windows treats as "this machine".
pub fn is_local_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    h == "localhost"
        || h == "::1"
        || h == "[::1]"
        || h == "127.0.0.1"
        || h.starts_with("127.")
}

/// True when something accepts TCP connections on host:port.
pub fn port_is_listening(host: &str, port: u16) -> bool {
    let addr = if host.trim().eq_ignore_ascii_case("localhost") {
        std::net::IpAddr::from([127, 0, 0, 1])
    } else {
        match host.trim().parse::<std::net::IpAddr>() {
            Ok(ip) => ip,
            Err(_) => return false,
        }
    };
    std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::new(addr, port),
        std::time::Duration::from_millis(400),
    )
    .is_ok()
}

/// Detect a stale local proxy: enabled, pointing at this machine, and
/// nothing listening there. Returns the stale `host:port` string so the
/// caller can report it. `None` = proxy is fine / disabled / remote.
pub fn stale_local_proxy() -> Option<String> {
    #[cfg(windows)]
    {
        if !imp::is_enabled() {
            return None;
        }
        let server = imp::current_server();
        let (host, port) = parse_proxy_server(&server)?;
        if !is_local_host(&host) {
            return None; // user's own remote/corporate proxy — do not touch
        }
        if port_is_listening(&host, port) {
            return None; // a local proxy is actually serving (ours or another app)
        }
        Some(format!("{}:{}", host, port))
    }
    #[cfg(not(windows))]
    {
        None // gsettings environments: nothing reliable to detect
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_host_port() {
        assert_eq!(
            parse_proxy_server("127.0.0.1:10809"),
            Some(("127.0.0.1".into(), 10809))
        );
        assert_eq!(
            parse_proxy_server("localhost:8080"),
            Some(("localhost".into(), 8080))
        );
    }

    #[test]
    fn parses_per_protocol_form() {
        assert_eq!(
            parse_proxy_server("http=127.0.0.1:10809;https=127.0.0.1:10809;ftp=..."),
            Some(("127.0.0.1".into(), 10809))
        );
    }

    #[test]
    fn parses_ipv6_form() {
        assert_eq!(
            parse_proxy_server("[::1]:10809"),
            Some(("::1".into(), 10809))
        );
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(parse_proxy_server(""), None);
        assert_eq!(parse_proxy_server("noport"), None);
        assert_eq!(parse_proxy_server("host:notanumber"), None);
    }

    #[test]
    fn local_host_detection() {
        assert!(is_local_host("localhost"));
        assert!(is_local_host("LOCALHOST"));
        assert!(is_local_host("127.0.0.1"));
        assert!(is_local_host("127.1.2.3"));
        assert!(is_local_host("::1"));
        assert!(!is_local_host("192.168.1.1"));
        assert!(!is_local_host("proxy.corp.example.com"));
    }

    #[test]
    fn port_liveness_real_listener() {
        use std::net::TcpListener;
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = l.local_addr().unwrap().port();
        assert!(port_is_listening("127.0.0.1", port));
        // something that is definitely not listening: high random port
        assert!(!port_is_listening("127.0.0.1", 1));
    }

    #[test]
    fn stale_detection_never_panics() {
        // On non-Windows this is always None; on Windows it must not
        // panic regardless of registry state.
        let _ = stale_local_proxy();
    }
}
