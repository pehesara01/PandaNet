//! Download the official Xray-core from GitHub releases into a local dir.
//!
//! Flow:
//!   1. Ask the GitHub API for the latest release (fallback to a pinned
//!      version if rate-limited).
//!   2. Stream the platform zip to disk, reporting progress.
//!   3. Extract xray(.exe) + geoip.dat + geosite.dat into `dest_dir`.

use std::path::{Path, PathBuf};

use futures_util::StreamExt;

pub const REPO: &str = "XTLS/Xray-core";
pub const FALLBACK_VERSION: &str = "v26.11.9";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorePlatform {
    WindowsX64,
    WindowsArm64,
    LinuxX64,
    LinuxArm64,
    MacosX64,
    MacosArm64,
}

impl CorePlatform {
    pub fn current() -> Self {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("windows", "x86_64") => Self::WindowsX64,
            ("windows", "aarch64") => Self::WindowsArm64,
            ("linux", "x86_64") => Self::LinuxX64,
            ("linux", "aarch64") => Self::LinuxArm64,
            ("macos", "x86_64") => Self::MacosX64,
            ("macos", "aarch64") => Self::MacosArm64,
            _ => Self::LinuxX64,
        }
    }

    pub fn asset_name(&self) -> &'static str {
        match self {
            Self::WindowsX64 => "Xray-windows-64.zip",
            Self::WindowsArm64 => "Xray-windows-arm64-v8a.zip",
            Self::LinuxX64 => "Xray-linux-64.zip",
            Self::LinuxArm64 => "Xray-linux-arm64-v8a.zip",
            Self::MacosX64 => "Xray-macos-64.zip",
            Self::MacosArm64 => "Xray-macos-arm64-v8a.zip",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::WindowsX64 => "windows-x86_64",
            Self::WindowsArm64 => "windows-arm64",
            Self::LinuxX64 => "linux-x86_64",
            Self::LinuxArm64 => "linux-arm64",
            Self::MacosX64 => "macos-x86_64",
            Self::MacosArm64 => "macos-arm64",
        }
    }
}

/// Resolve the download URL + version for the newest release.
async fn latest_asset_url(platform: CorePlatform) -> Result<(String, String), String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    let api = format!("https://api.github.com/repos/{}/releases/latest", REPO);
    let resp = client
        .get(&api)
        .header("User-Agent", "PandaNet-Updater")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if resp.status().is_success() {
        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let tag = json["tag_name"].as_str().unwrap_or(FALLBACK_VERSION).to_string();
        let asset = platform.asset_name();
        if let Some(url) = json["assets"]
            .as_array()
            .and_then(|arr| arr.iter().find(|a| a["name"].as_str() == Some(asset)))
            .and_then(|a| a["browser_download_url"].as_str())
        {
            return Ok((url.to_string(), tag));
        }
    }
    // API rate-limited or shape unexpected: use the pinned fallback.
    let url = format!(
        "https://github.com/{}/{}/releases/download/{}/{}",
        REPO.split('/').next().unwrap_or("XTLS"),
        REPO.split('/').nth(1).unwrap_or("Xray-core"),
        FALLBACK_VERSION,
        platform.asset_name()
    );
    Ok((url, FALLBACK_VERSION.to_string()))
}

/// Download + extract Xray core. `progress(received, total)` is called during
/// the download. Returns the path of the xray binary.
pub async fn download_core(
    dest_dir: &Path,
    platform: CorePlatform,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    let (url, version) = latest_asset_url(platform).await?;
    let zip_path = dest_dir.join("xray-core.zip");

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(&url)
        .header("User-Agent", "PandaNet-Updater")
        .send()
        .await
        .map_err(|e| format!("download failed: {}", e))?
        .error_for_status()
        .map_err(|e| format!("server returned error: {}", e))?;

    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&zip_path)
        .await
        .map_err(|e| e.to_string())?;
    let mut received: u64 = 0;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        tokio::io::AsyncWriteExt::write_all(&mut file, &chunk)
            .await
            .map_err(|e| e.to_string())?;
        received += chunk.len() as u64;
        progress(received, total);
    }
    drop(file);

    extract_zip(&zip_path, dest_dir, platform)?;
    let _ = std::fs::remove_file(&zip_path);

    let bin_name = if cfg!(windows) { "xray.exe" } else { "xray" };
    let bin = dest_dir.join(bin_name);
    if !bin.is_file() {
        return Err("zip did not contain the xray binary".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755));
    }
    let _ = std::fs::write(dest_dir.join("core-version.txt"), version);
    Ok(bin)
}

fn extract_zip(zip_path: &Path, dest_dir: &Path, platform: CorePlatform) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;

    let bin_name = if platform_is_windows(platform) { "xray.exe" } else { "xray" };
    let wanted = [bin_name, "geoip.dat", "geosite.dat", "wintun.dll"];

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        let base = name.rsplit('/').next().unwrap_or(&name).to_string();
        if wanted.contains(&base.as_str()) {
            let out_path = dest_dir.join(&base);
            let mut out = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn platform_is_windows(p: CorePlatform) -> bool {
    matches!(p, CorePlatform::WindowsX64 | CorePlatform::WindowsArm64)
}

// ---------------------------------------------------------------------
// VPN (TUN) layer — sing-box + the official WireGuard wintun driver
// ---------------------------------------------------------------------

pub const SINGBOX_REPO: &str = "SagerNet/sing-box";
pub const SINGBOX_FALLBACK_VERSION: &str = "v1.14.4";

/// Official wintun.dll (WireGuard project). The pinned build and its
/// SHA-256 — verified after download so a tampered/mis-routed file can
/// never load as a driver on the user's machine.
pub const WINTUN_URL: &str = "https://www.wintun.net/builds/wintun-0.14.1.zip";
pub const WINTUN_SHA256: &str = "e5da8447dc2c320edc0fc52fa01885c103de8c118481f683643cacc3220dafce";

/// SHA-256 of a file (streamed, constant memory).
fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 65536];
    use std::io::Read;
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

async fn latest_singbox_url(platform: CorePlatform) -> Result<(String, String), String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let api = format!("https://api.github.com/repos/{}/releases/latest", SINGBOX_REPO);
    let resp = client
        .get(&api)
        .header("User-Agent", "PandaNet-Updater")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let asset = if resp.status().is_success() {
        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let tag = json["tag_name"].as_str().unwrap_or(SINGBOX_FALLBACK_VERSION).to_string();
        let name = format!(
            "sing-box-{}-{}.zip",
            tag.trim_start_matches('v'),
            match platform {
                CorePlatform::WindowsX64 => "windows-amd64",
                CorePlatform::WindowsArm64 => "windows-arm64",
                _ => "windows-amd64",
            }
        );
        json["assets"]
            .as_array()
            .and_then(|arr| arr.iter().find(|a| a["name"].as_str() == Some(name.as_str())))
            .and_then(|a| a["browser_download_url"].as_str())
            .map(|u| (u.to_string(), tag))
    } else {
        None
    };
    Ok(asset.unwrap_or_else(|| {
        let tag = SINGBOX_FALLBACK_VERSION.to_string();
        let url = format!(
            "https://github.com/{}/releases/download/{}/sing-box-{}-windows-amd64.zip",
            SINGBOX_REPO,
            tag,
            tag.trim_start_matches('v')
        );
        (url, tag)
    }))
}

/// Download + extract the VPN (TUN) layer: `sing-box.exe` and the official
/// `wintun.dll` driver into `dest_dir` (the app's `tun/` data dir).
/// `progress(received, total)` fires during the sing-box download.
pub async fn download_tun_layer(
    dest_dir: &Path,
    platform: CorePlatform,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    // 1. wintun.dll (pinned build + hash-verified)
    let wintun_path = dest_dir.join("wintun.dll");
    let wintun_ok = wintun_path.is_file()
        && matches!(sha256_file(&wintun_path), Ok(h) if h == WINTUN_SHA256);
    if !wintun_ok {
        let zip_path = dest_dir.join("wintun.zip");
        download_to(&WINTUN_URL, &zip_path, &|_, _| {}).await?;
        let verified = matches!(sha256_file(&zip_path), Ok(h) if h == WINTUN_SHA256);
        if !verified {
            let _ = std::fs::remove_file(&zip_path);
            return Err("wintun.dll download failed integrity check (SHA-256 mismatch)".into());
        }
        // extract only the amd64 driver — matches the x64 app build
        let wanted = if matches!(platform, CorePlatform::WindowsArm64) {
            "arm64/wintun.dll"
        } else {
            "amd64/wintun.dll"
        };
        extract_zip_entry(&zip_path, &[(wanted, &wintun_path)])?;
        let _ = std::fs::remove_file(&zip_path);
        if !wintun_path.is_file() {
            return Err("wintun archive did not contain the driver".into());
        }
    }

    // 2. sing-box (only the exe — libcronet.dll is not needed for tun+socks)
    let bin_name = if cfg!(windows) { "sing-box.exe" } else { "sing-box" };
    let bin = dest_dir.join(bin_name);
    let (url, version) = latest_singbox_url(platform).await?;
    let zip_path = dest_dir.join("sing-box.zip");
    download_to(&url, &zip_path, progress).await?;
    let wanted_exe = if platform_is_windows(platform) { "sing-box.exe" } else { "sing-box" };
    extract_zip_entry(&zip_path, &[(wanted_exe, &bin)])?;
    let _ = std::fs::remove_file(&zip_path);
    if !bin.is_file() {
        return Err("sing-box archive did not contain the binary".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755));
    }
    let _ = std::fs::write(dest_dir.join("singbox-version.txt"), version);
    Ok(bin)
}

/// Stream `url` to `dest`, calling `progress(received, total)`.
async fn download_to(
    url: &str,
    dest: &Path,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(url)
        .header("User-Agent", "PandaNet-Updater")
        .send()
        .await
        .map_err(|e| format!("download failed: {}", e))?
        .error_for_status()
        .map_err(|e| format!("server returned error: {}", e))?;
    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(dest).await.map_err(|e| e.to_string())?;
    let mut received: u64 = 0;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        tokio::io::AsyncWriteExt::write_all(&mut file, &chunk)
            .await
            .map_err(|e| e.to_string())?;
        received += chunk.len() as u64;
        progress(received, total);
    }
    Ok(())
}

/// Extract the first archive entry matching `wanted` (by suffix) to `out`.
fn extract_zip_entry(zip_path: &Path, entries: &[(&str, &Path)]) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    'outer: for (wanted, out) in entries {
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().replace('\\', "/");
            if name.ends_with(wanted) {
                let mut out_file = std::fs::File::create(out).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
                continue 'outer;
            }
        }
        return Err(format!("entry {} not found in archive", wanted));
    }
    Ok(())
}
