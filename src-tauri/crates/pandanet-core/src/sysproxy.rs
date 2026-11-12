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
}

#[cfg(windows)]
pub use imp::{backup, clear, restore, set, ProxyBackup};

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
