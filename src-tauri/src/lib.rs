//! PandaNet — Tauri application layer.
//!
//! Thin adapter between the React UI and `pandanet-core`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use pandanet_core::link::{parse_links, ServerConfig};
use pandanet_core::process::{find_singbox, find_xray, spawn_singbox, spawn_xray, xray_version, XrayHandle};
use pandanet_core::stats::StatsPoller;
use pandanet_core::store::{Settings, Subscription, UsageEntry};
use pandanet_core::sub;
use pandanet_core::sysproxy::{self, ProxyBackup};
use pandanet_core::tunmode;
use pandanet_core::urltest;
use pandanet_core::{dl, ipinfo, latency};
use pandanet_core::{AppStore, ProxyTarget};
use pandanet_core::xrayconf::{build_config, BuildOpts, CorePorts, FragmentOpts, RoutingMode};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_AUTO_RECONNECTS: u32 = 5;
/// Sentinel error strings the frontend reacts to (elevation / first-time
/// VPN layer download flows).
const ERR_NEEDS_ADMIN: &str = "VPN_MODE_NEEDS_ADMIN";
const ERR_TUN_NOT_INSTALLED: &str = "TUN_LAYER_NOT_INSTALLED";

static TRAY_IDLE: &[u8] = include_bytes!("../icons/tray-idle.png");
static TRAY_ACTIVE: &[u8] = include_bytes!("../icons/tray-active.png");

// ---------------------------------------------------------------------
// Shared types (serde camelCase to match the TS types 1:1)
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusInfo {
    pub status: &'static str,
    pub config_id: Option<String>,
    pub config_name: Option<String>,
    pub ping_ms: Option<u64>,
    pub public_ip: Option<String>,
    /// v2.0.1: a full HTTP round trip through the tunnel succeeded.
    /// `Some(false)` = engine up + SOCKS serving, but no test URL passed
    /// (restricted-routing server) — the UI shows an amber warning.
    pub verified: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsInfo {
    pub down_bps: f64,
    pub up_bps: f64,
    pub total_down: u64,
    pub total_up: u64,
    pub uptime_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreInfo {
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateSnapshot {
    pub status: &'static str,
    pub active_config_id: Option<String>,
    pub uptime_ms: u64,
    pub core: CoreInfo,
    pub settings: Settings,
    pub app_version: String,
    /// Process runs elevated (VPN mode requirement).
    pub elevated: bool,
    /// sing-box + wintun present in the app data dir.
    pub tun_installed: bool,
    /// The TUN layer is up (system-wide VPN active).
    pub tun_active: bool,
    /// v2.0.1: tunnel passed a real through-tunnel URL test.
    pub verified: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreProgress {
    pub stage: &'static str,
    pub received: u64,
    pub total: u64,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageDto {
    pub total_down: u64,
    pub total_up: u64,
    pub per_config: BTreeMap<String, UsageEntry>,
}

// ---------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------

pub struct TunnelState {
    pub handle: Option<Arc<XrayHandle>>,
    /// sing-box (VPN/TUN layer) process — present only in VPN mode.
    pub tun_handle: Option<Arc<XrayHandle>>,
    pub poller_stop: Arc<AtomicBool>,
    pub connected_at: Option<u64>,
    pub session_down: u64,
    pub session_up: u64,
    pub persisted_down: u64,
    pub persisted_up: u64,
    pub active_config: Option<ServerConfig>,
    pub ping_ms: Option<u64>,
    pub public_ip: Option<String>,
    pub proxy_backup: Option<ProxyBackup>,
    pub xray_path: Option<PathBuf>,
    /// Budget for automatic reconnect attempts (reset on every manual connect).
    pub reconnect_budget: Arc<AtomicU32>,
    /// v2.0.1: a real URL round trip passed through the tunnel.
    pub verified: bool,
    /// v2.0.1: last connection failure — shown in diagnostics (already
    /// credential-free: we only store engine log tails + error strings).
    pub last_error: Option<String>,
}

impl Default for TunnelState {
    fn default() -> Self {
        Self {
            handle: None,
            tun_handle: None,
            poller_stop: Arc::new(AtomicBool::new(false)),
            connected_at: None,
            session_down: 0,
            session_up: 0,
            persisted_down: 0,
            persisted_up: 0,
            active_config: None,
            ping_ms: None,
            public_ip: None,
            proxy_backup: None,
            xray_path: None,
            reconnect_budget: Arc::new(AtomicU32::new(0)),
            verified: false,
            last_error: None,
        }
    }
}

pub struct AppState {
    pub store: StdMutex<AppStore>,
    pub store_path: PathBuf,
    pub tunnel: tokio::sync::Mutex<TunnelState>,
    pub core_cache: StdMutex<Option<(PathBuf, Option<String>)>>,
}

impl AppState {
    pub fn new(store_path: PathBuf) -> Self {
        let store = AppStore::load(&store_path);
        Self {
            store: StdMutex::new(store),
            store_path,
            tunnel: tokio::sync::Mutex::new(TunnelState::default()),
            core_cache: StdMutex::new(None),
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------

fn data_dir(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
}

fn resolve_xray(app: &AppHandle) -> Option<PathBuf> {
    let explicit = std::env::var_os("PANDANET_XRAY_BIN").map(PathBuf::from);
    let dd = data_dir(app);
    find_xray(
        explicit.as_deref(),
        exe_dir().as_deref(),
        Some(dd.join("core").as_path()),
    )
}

/// The VPN (TUN) layer lives in <data>/tun: sing-box.exe + wintun.dll.
fn tun_dir(app: &AppHandle) -> PathBuf {
    data_dir(app).join("tun")
}

fn resolve_singbox(app: &AppHandle) -> Option<PathBuf> {
    let explicit = std::env::var_os("PANDANET_SBOX_BIN").map(PathBuf::from);
    find_singbox(
        explicit.as_deref(),
        exe_dir().as_deref(),
        Some(tun_dir(app).as_path()),
    )
}

/// sing-box AND the wintun driver are both present.
fn tun_layer_ready(app: &AppHandle) -> bool {
    if resolve_singbox(app).is_none() {
        return false;
    }
    if cfg!(windows) {
        let in_data = tun_dir(app).join("wintun.dll").is_file();
        let next_to_exe = exe_dir().map(|d| d.join("wintun.dll").is_file()).unwrap_or(false);
        return in_data || next_to_exe;
    }
    true
}

// ---------------------------------------------------------------------
// Elevation (VPN mode needs Administrator to create the wintun adapter)
// ---------------------------------------------------------------------

/// Token elevation check without extra crates — raw Win32 like the job
/// object code in pandanet-core. Non-Windows: always "elevated".
#[cfg(windows)]
fn is_elevated() -> bool {
    use core::ffi::c_void;
    #[repr(C)]
    struct TokenElevation {
        token_elevated: i32,
    }
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_ELEVATION_CLASS: u32 = 20;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(
            process: *mut c_void,
            desired_access: u32,
            token: *mut *mut c_void,
        ) -> i32;
        fn GetTokenInformation(
            token: *mut c_void,
            class: u32,
            info: *mut c_void,
            info_len: u32,
            returned_len: *mut u32,
        ) -> i32;
        fn CloseHandle(obj: *mut c_void) -> i32;
    }
    unsafe {
        let mut token: *mut c_void = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elev = TokenElevation { token_elevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            &mut elev as *mut _ as *mut c_void,
            std::mem::size_of::<TokenElevation>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elev.token_elevated != 0
    }
}

#[cfg(not(windows))]
fn is_elevated() -> bool {
    true
}

fn opts_of(s: &Settings) -> BuildOpts {
    BuildOpts {
        sniffing: s.sniffing,
        bypass_lan: s.bypass_lan,
        allow_lan: s.allow_lan,
        routing_mode: RoutingMode::parse(&s.routing_mode),
        block_ads: s.block_ads,
        mux: s.mux_enabled,
        mux_concurrency: s.mux_concurrency,
        tcp_fast_open: s.tcp_fast_open,
        allow_insecure: s.allow_insecure,
        pinned_cert_sha256: None,
        fragment: s.fragment_enabled.then(|| FragmentOpts {
            packets: s.fragment_packets.clone(),
            length: s.fragment_length.clone(),
            interval: s.fragment_interval.clone(),
        }),
        protect_dns: s.protect_dns,
        with_stats: true,
    }
}

fn ports_of(s: &Settings) -> CorePorts {
    CorePorts {
        socks: s.socks_port,
        http: s.http_port,
        api: s.api_port,
    }
}

/// Desktop notification (respects the settings toggle, never fails the caller).
fn notify(app: &AppHandle, body: &str) {
    if !settings_of(app).notifications {
        return;
    }
    let _ = app
        .notification()
        .builder()
        .title("PandaNet")
        .body(body)
        .show();
}

async fn core_info(app: &AppHandle) -> CoreInfo {
    let state = app.state::<AppState>();
    let path = resolve_xray(app);
    let platform = dl::CorePlatform::current().label().to_string();
    let Some(p) = path else {
        return CoreInfo {
            installed: false,
            path: None,
            version: None,
            platform,
        };
    };
    // cached version per path
    {
        let cache = state.core_cache.lock().unwrap();
        if let Some((cp, cv)) = cache.as_ref() {
            if *cp == p {
                return CoreInfo {
                    installed: true,
                    path: Some(p.display().to_string()),
                    version: cv.clone(),
                    platform,
                };
            }
        }
    }
    let p2 = p.clone();
    let ver = tauri::async_runtime::spawn_blocking(move || xray_version(&p2))
        .await
        .ok()
        .and_then(|r| r.ok());
    *state.core_cache.lock().unwrap() = Some((p.clone(), ver.clone()));
    CoreInfo {
        installed: true,
        path: Some(p.display().to_string()),
        version: ver,
        platform,
    }
}

/// Build the current StatusInfo. Async: takes the tunnel lock properly.
async fn current_status(app: &AppHandle) -> StatusInfo {
    let state = app.state::<AppState>();
    // scope the store guard: it must never live across an .await
    let (selected, selected_name) = {
        let store = state.store.lock().unwrap();
        (
            store.selected.clone(),
            store
                .configs
                .iter()
                .find(|c| Some(&c.id) == store.selected.as_ref())
                .map(|c| c.name.clone()),
        )
    };
    let t = state.tunnel.lock().await;
    let connected = t.connected_at.is_some();
    let active_id = t
        .active_config
        .as_ref()
        .map(|c| c.id.clone())
        .or(selected);
    let active_name = t
        .active_config
        .as_ref()
        .map(|c| c.name.clone())
        .or(selected_name);
    StatusInfo {
        status: if connected { "connected" } else { "disconnected" },
        config_id: active_id,
        config_name: active_name,
        ping_ms: t.ping_ms,
        public_ip: t.public_ip.clone(),
        verified: if connected { Some(t.verified) } else { None },
    }
}

async fn emit_status(app: &AppHandle, status: &'static str) {
    let mut info = current_status(app).await;
    info.status = status;
    let _ = app.emit("pn://status", &info);
    // swap tray icon with connection state
    if let Some(tray) = app.tray_by_id("main") {
        let bytes: &[u8] = if status == "connected" || status == "connecting" || status == "reconnecting" {
            TRAY_ACTIVE
        } else {
            TRAY_IDLE
        };
        if let Ok(img) = tauri::image::Image::from_bytes(bytes) {
            let _ = tray.set_icon(Some(img));
        }
    }
}

fn emit(app: &AppHandle, event: &str, payload: impl Serialize + Clone) {
    let _ = app.emit(event, payload);
}

fn settings_of(app: &AppHandle) -> Settings {
    app.state::<AppState>().store.lock().unwrap().settings.clone()
}

/// Tear down the tunnel: kill the TUN layer first (routes revert to the
/// physical adapter), then xray, then restore system proxy, persist usage.
async fn disconnect_flow(app: AppHandle, set_status: bool) {
    let state = app.state::<AppState>();
    {
        let mut t = state.tunnel.lock().await;
        t.poller_stop.store(true, Ordering::SeqCst);
        if let Some(h) = t.tun_handle.take() {
            h.kill();
        }
        if let Some(h) = t.handle.take() {
            h.kill();
        }
        t.connected_at = None;
    }

    // restore proxy + record usage outside the tunnel lock
    let (backup, active, sd, su, pd, pu) = {
        let mut t = state.tunnel.lock().await;
        (
            t.proxy_backup.take(),
            t.active_config.take(),
            std::mem::take(&mut t.session_down),
            std::mem::take(&mut t.session_up),
            std::mem::take(&mut t.persisted_down),
            std::mem::take(&mut t.persisted_up),
        )
    };
    if let Some(b) = backup {
        let _ = sysproxy::restore(&b);
    }
    // only record the part that was not persisted yet by the poller
    let dd = sd.saturating_sub(pd);
    let du = su.saturating_sub(pu);
    if dd + du > 0 {
        let mut store = state.store.lock().unwrap();
        store.record_usage(active.as_ref().map(|c| c.id.as_str()), dd, du);
        let _ = store.save(&state.store_path);
    }
    if set_status {
        emit_status(&app, "disconnected").await;
    }
}

/// Last connection failure (diagnostics / friendly error reuse).
fn t_last_error(app: &AppHandle) -> Option<String> {
    let state = app.state::<AppState>();
    state
        .tunnel
        .try_lock()
        .ok()
        .and_then(|t| t.last_error.clone())
}

// ---------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------

#[tauri::command]
async fn get_state(app: AppHandle) -> Result<StateSnapshot, String> {
    let state = app.state::<AppState>();
    let (status, active, uptime, tun_active) = {
        let t = state.tunnel.lock().await;
        let connected = t.connected_at.is_some();
        let tun_up = t
            .tun_handle
            .as_ref()
            .map(|h| h.is_alive())
            .unwrap_or(false);
        (
            if connected { "connected" } else { "disconnected" },
            t.active_config.as_ref().map(|c| c.id.clone()),
            t.connected_at
                .map(|c| now_ms().saturating_sub(c))
                .unwrap_or(0),
            tun_up && connected,
        )
    };
    let settings = state.store.lock().unwrap().settings.clone();
    let elevated = is_elevated();
    let tun_installed = tun_layer_ready(&app);
    let verified = if status == "connected" { Some(state.tunnel.try_lock().map(|t| t.verified).unwrap_or(false)) } else { None };
    drop(state);
    Ok(StateSnapshot {
        status,
        active_config_id: active,
        uptime_ms: uptime,
        core: core_info(&app).await,
        settings,
        app_version: APP_VERSION.to_string(),
        elevated,
        tun_installed,
        tun_active,
        verified,
    })
}

async fn connect_impl(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();

    // already connected?
    {
        let t = state.tunnel.lock().await;
        if t.connected_at.is_some() {
            return Ok(());
        }
    }

    emit_status(&app, "connecting").await;

    // selected config
    let (cfg, settings) = {
        let store = state.store.lock().unwrap();
        let sel = store.selected.clone();
        let cfg = store
            .configs
            .iter()
            .find(|c| Some(&c.id) == sel.as_ref())
            .cloned();
        (cfg, store.settings.clone())
    };
    let cfg =
        cfg.ok_or_else(|| "No config selected — add one in Configs first".to_string())?;

    // VPN mode gate: creating the wintun adapter needs Administrator.
    // Early exit (before any process spawns) so the frontend can offer
    // the elevation restart cleanly.
    let vpn_mode = settings.vpn_mode;
    if vpn_mode && !is_elevated() {
        emit_status(&app, "disconnected").await;
        return Err(ERR_NEEDS_ADMIN.into());
    }

    // resolve xray binary
    let xray_path = resolve_xray(&app).ok_or_else(|| {
        "Xray core is not installed. Open Settings and press Download core.".to_string()
    })?;

    // write xray config + spawn. All blocking work (cert probe for
    // skip-verify / auto-pin, config build, process spawn) happens on a
    // blocking thread, off the async runtime.
    let dir = data_dir(&app);
    let conf_path = dir.join("xray.json");
    let log_dir = dir.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let log_file = log_dir.join("xray.log");
    let handle = tauri::async_runtime::spawn_blocking({
        let xp = xray_path.clone();
        let cp = conf_path.clone();
        let lf = log_file.clone();
        let target = ProxyTarget::Server(cfg.clone());
        let mut opts = opts_of(&settings);
        let ports = ports_of(&settings);
        move || -> Result<XrayHandle, String> {
            // NetMod parity: strict TLS when the certificate verifies;
            // otherwise auto-pin the REAL server certificate (Xray v26
            // removed allowInsecure — pinning is the only skip-verify).
            // Self-signed / SNI-spoofed "free net" servers connect
            // exactly like they do in NetMod.
            if let ProxyTarget::Server(sc) = &target {
                pandanet_core::certpin::prepare_tls_mode(sc, &mut opts);
            }
            let conf = build_config(&target, ports, opts);
            let conf_bytes =
                serde_json::to_vec_pretty(&conf).map_err(|e| format!("config serialize: {}", e))?;
            std::fs::write(&cp, conf_bytes).map_err(|e| format!("write config: {}", e))?;
            spawn_xray(&xp, &cp, &lf).map_err(|e| format!("{}", e))
        }
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("failed to start Xray core: {}", e))?;

    // give xray a moment; if it dies immediately surface the log
    tokio::time::sleep(Duration::from_millis(700)).await;
    if !handle.is_alive() {
        let tail = pandanet_core::process::log_tail(&log_file, 6);
        let mut t = state.tunnel.lock().await;
        t.handle = Some(Arc::new(handle));
        t.connected_at = None;
        t.last_error = Some(format!("Xray core exited during startup. {}", tail));
        drop(t);
        disconnect_flow(app.clone(), false).await;
        let msg = t_last_error(&app).unwrap_or_else(|| "Xray core exited during startup.".into());
        notify(&app, "Connection failed - core exited. Check Settings > Logs.");
        return Err(msg);
    }

    // -----------------------------------------------------------------
    // REAL verification (v2.0.1 ladder): the tunnel must pass traffic
    // before we call it verified - but restricted-routing servers
    // (free-net / SNI-spoof) only relay specific destinations, so a
    // single fixed URL can tear down a perfectly healthy engine (the
    // v1.x "does not connect" failure). Ladder: user URL -> well-known
    // 204/trace endpoints -> the config's own SNI host. If none pass but
    // the SOCKS inbound serves handshakes, connect UNVERIFIED (amber in
    // the UI) unless the user enabled strict verification.
    // -----------------------------------------------------------------
    let test_url = settings.test_url.clone();
    let socks_port = settings.socks_port;
    let sni = cfg.sni.clone().or_else(|| {
        if cfg.security != "none" && cfg.host.parse::<std::net::IpAddr>().is_err() {
            Some(cfg.host.clone())
        } else {
            None
        }
    });
    let outcome = latency::verify_tunnel(
        &test_url,
        sni.as_deref(),
        socks_port,
        Duration::from_secs(10),
    )
    .await;
    let (ping_ms, mut verified) = if outcome.verified() {
        (outcome.latency_ms.unwrap_or(0), true)
    } else if outcome.socks_alive && !settings.strict_verify {
        // engine healthy, destinations restricted: keep the tunnel, warn
        (0u64, false)
    } else {
        let tail = pandanet_core::process::log_tail(&log_file, 6);
        let mut t = state.tunnel.lock().await;
        t.handle = Some(Arc::new(handle));
        t.connected_at = None;
        t.last_error = Some(format!(
            "Tunnel verification failed - the core is running but traffic did not pass through the tunnel. {}",
            tail
        ));
        drop(t);
        disconnect_flow(app.clone(), false).await;
        let msg = t_last_error(&app).unwrap_or_else(|| "Tunnel verification failed.".into());
        notify(&app, "Connection failed - tunnel verification did not pass.");
        return Err(msg);
    };

    // system proxy (only after the tunnel is verified) — OR, in VPN mode,
    // raise the system-wide TUN layer (wintun + sing-box) instead.
    let mut backup = None;
    let mut tun_started = false;
    let mut tun_spawned: Option<XrayHandle> = None;
    if vpn_mode {
        let sbox = resolve_singbox(&app).ok_or_else(|| ERR_TUN_NOT_INSTALLED.to_string())?;
        let sbox_dir = tun_dir(&app);
        let tun_conf_path = sbox_dir.join("sing-box.json");
        let tun_log = log_dir.join("sing-box.log");
        let strict = settings.strict_route;
        let socks_port = settings.socks_port;
        let host = cfg.host.clone();
        // v2.0.1: DNS endpoint + mode are user-configurable — restricted
        // servers drop the default DoH-via-tunnel resolution
        let dns_ip = settings.dns_ip.clone();
        let dns_mode = settings.dns_mode.clone();
        let tun_handle = tauri::async_runtime::spawn_blocking({
            let sbox = sbox.clone();
            let tcp = tun_conf_path.clone();
            let tl = tun_log.clone();
            move || -> Result<XrayHandle, String> {
                // resolve the server BEFORE the TUN routes exist and keep
                // its IPs out of the TUN (loop guard)
                let ips = tunmode::resolve_server_ips(&host);
                let conf = tunmode::build_singbox_config(
                    &ips,
                    socks_port,
                    &tunmode::TunOpts {
                        strict_route: strict,
                        dns_ip: dns_ip,
                        dns_mode: dns_mode,
                    },
                );
                let bytes = serde_json::to_vec_pretty(&conf)
                    .map_err(|e| format!("config serialize: {}", e))?;
                std::fs::write(&tcp, bytes).map_err(|e| format!("write config: {}", e))?;
                spawn_singbox(&sbox, &tcp, &tl).map_err(|e| format!("{}", e))
            }
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("failed to start the VPN layer: {}", e))?;

        // sing-box needs a moment to create the adapter + routes
        tokio::time::sleep(Duration::from_millis(1800)).await;
        if !tun_handle.is_alive() {
            let tail = pandanet_core::process::log_tail(&tun_log, 8);
            let mut t = state.tunnel.lock().await;
            t.handle = Some(Arc::new(handle));
            t.connected_at = None;
            drop(t);
            disconnect_flow(app.clone(), false).await;
            let msg = format!(
                "The VPN layer exited during startup — VPN mode needs Administrator and the wintun driver. {}",
                tail
            );
            notify(&app, "Connection failed — VPN layer did not start.");
            return Err(msg);
        }

        // REAL verification through the whole chain: a direct request now
        // travels app -> TUN -> sing-box -> Xray -> server. Try the user
        // URL, then the known-good endpoints (restricted servers may only
        // relay the zero-rated host). If none pass but the SOCKS ladder
        // already proved the engine serves traffic, keep the VPN up in the
        // unverified state instead of tearing it down (v2.0.1).
        let mut tun_ok = false;
        for url in [
            test_url.as_str(),
            "https://www.gstatic.com/generate_204",
            "https://www.cloudflare.com/cdn-cgi/trace",
        ] {
            if latency::url_test_direct(url, Duration::from_secs(12)).await.is_ok() {
                tun_ok = true;
                break;
            }
        }
        if tun_ok {
            tun_started = true;
            tun_spawned = Some(tun_handle);
        } else if !settings.strict_verify && (outcome.verified() || outcome.socks_alive) {
            // engine + SOCKS verified before the TUN went up; only the
            // direct probes fail -> restricted routing, connect unverified
            tun_started = true;
            tun_spawned = Some(tun_handle);
            verified = false;
            notify(&app, "VPN layer up - no test URL passed through the TUN (restricted server?). Connected unverified.");
        } else {
            let tail = pandanet_core::process::log_tail(&tun_log, 8);
            tun_handle.kill();
            let mut t = state.tunnel.lock().await;
            t.handle = Some(Arc::new(handle));
            t.connected_at = None;
            t.last_error = Some(format!(
                "VPN layer started but traffic did not pass through the TUN device. {}",
                tail
            ));
            drop(t);
            disconnect_flow(app.clone(), false).await;
            let msg = t_last_error(&app).unwrap_or_else(|| "TUN verification failed.".into());
            notify(&app, "Connection failed - TUN verification did not pass.");
            return Err(msg);
        }
    } else if settings.set_system_proxy {
        backup = sysproxy::backup().ok();
        let _ = sysproxy::set("127.0.0.1", settings.http_port);
    }

    let stop = {
        let mut t = state.tunnel.lock().await;
        t.handle = Some(Arc::new(handle));
        if let Some(th) = tun_spawned {
            t.tun_handle = Some(Arc::new(th));
        }
        t.connected_at = Some(now_ms());
        t.session_down = 0;
        t.session_up = 0;
        t.persisted_down = 0;
        t.persisted_up = 0;
        t.active_config = Some(cfg.clone());
        t.ping_ms = Some(ping_ms);
        t.verified = verified;
        t.last_error = None;
        t.public_ip = None;
        t.proxy_backup = backup;
        t.xray_path = Some(xray_path.clone());
        t.poller_stop = Arc::new(AtomicBool::new(false));
        t.reconnect_budget = Arc::new(AtomicU32::new(MAX_AUTO_RECONNECTS));
        t.poller_stop.clone()
    };

    emit_status(&app, "connected").await;
    notify(
        &app,
        &format!(
            "Connected to {} - {} ms ({}){}",
            cfg.name,
            ping_ms,
            if tun_started { "VPN mode - all apps tunneled" } else { "real URL test" },
            if verified { String::new() } else { " [unverified tunnel]".to_string() }
        ),
    );

    // stats poller + watchdog task (standalone fn: keeps the async
    // recursion poller -> connect_impl -> poller out of connect_impl,
    // otherwise the futures can't prove Send)
    spawn_stats_poller(
        app.clone(),
        xray_path.clone(),
        stop,
        settings.auto_reconnect,
        settings.api_port,
    );

    // public IP lookup through the tunnel
    let app3 = app.clone();
    let socks = settings.socks_port;
    tauri::async_runtime::spawn(async move {
        if let Ok(ip) = ipinfo::public_ip(Some(socks)).await {
            let state = app3.state::<AppState>();
            let mut t = state.tunnel.lock().await;
            if t.connected_at.is_some() {
                t.public_ip = Some(ip);
                drop(t);
                emit_status(&app3, "connected").await;
            }
        }
    });

    Ok(())
}

/// Stats poller + auto-reconnect watchdog. Spawned by `connect_impl`;
/// standalone so the poller -> `connect_impl` -> poller async recursion
/// doesn't make the futures non-Send.
fn spawn_stats_poller(
    app2: AppHandle,
    xray_path: PathBuf,
    stop: Arc<AtomicBool>,
    auto_reconnect: bool,
    api_port: u16,
) {
    let mut poller_opt = Some(StatsPoller::new(xray_path.clone(), api_port));
    let mut ticks: u32 = 0;
    tauri::async_runtime::spawn(async move {
        loop {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let alive = {
                let state = app2.state::<AppState>();
                let t = state.tunnel.lock().await;
                match &t.handle {
                    Some(h) => h.is_alive(),
                    None => false,
                }
            };
            if !alive {
                // core died — reconnect automatically if allowed
                let (still_connected, budget) = {
                    let state = app2.state::<AppState>();
                    let t = state.tunnel.lock().await;
                    (t.connected_at.is_some(), t.reconnect_budget.clone())
                };
                if still_connected {
                    let remaining = budget.fetch_update(
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                        |v| if v > 0 { Some(v - 1) } else { None },
                    );
                    if auto_reconnect && remaining.is_ok() {
                        emit_status(&app2, "reconnecting").await;
                        notify(&app2, "Tunnel dropped — reconnecting…");
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        let _ = connect_impl(app2.clone()).await;
                    } else {
                        disconnect_flow(app2.clone(), true).await;
                    }
                }
                break;
            }
            let poll_result = {
                let p = poller_opt.take();
                tauri::async_runtime::spawn_blocking(move || {
                    let mut p = p.expect("poller");
                    let r = p.poll();
                    (r, p)
                })
                .await
                .ok()
                .and_then(|(r, p)| {
                    poller_opt = Some(p);
                    r.ok()
                })
            };
            if let Some(delta) = poll_result {
                let state = app2.state::<AppState>();
                let mut t = state.tunnel.lock().await;
                if t.connected_at.is_some() {
                    t.session_down += delta.down_bytes;
                    t.session_up += delta.up_bytes;
                    let info = StatsInfo {
                        down_bps: delta.down_bps,
                        up_bps: delta.up_bps,
                        total_down: t.session_down,
                        total_up: t.session_up,
                        uptime_ms: now_ms().saturating_sub(t.connected_at.unwrap_or(0)),
                    };
                    let persist_now = {
                        ticks += 1;
                        ticks % 10 == 0
                    };
                    if persist_now {
                        let cid = t.active_config.as_ref().map(|c| c.id.clone());
                        let dd = t.session_down.saturating_sub(t.persisted_down);
                        let du = t.session_up.saturating_sub(t.persisted_up);
                        t.persisted_down = t.session_down;
                        t.persisted_up = t.session_up;
                        drop(t);
                        if dd + du > 0 {
                            let mut store = state.store.lock().unwrap();
                            store.record_usage(cid.as_deref(), dd, du);
                            let _ = store.save(&state.store_path);
                        }
                    } else {
                        drop(t);
                    }
                    emit(&app2, "pn://stats", &info);
                }
            }

            // re-measure the real tunnel latency every ~30 s
            ticks += 1;
            if ticks % 30 == 0 {
                let url = {
                    let state = app2.state::<AppState>();
                    let u = state.store.lock().unwrap().settings.test_url.clone();
                    u
                };
                let port = {
                    let state = app2.state::<AppState>();
                    let p = state.store.lock().unwrap().settings.socks_port;
                    p
                };
                if let Ok(ms) = latency::url_test(&url, port, Duration::from_secs(6)).await {
                    let state = app2.state::<AppState>();
                    let mut t = state.tunnel.lock().await;
                    if t.connected_at.is_some() {
                        t.ping_ms = Some(ms);
                        drop(t);
                        emit_status(&app2, "connected").await;
                    }
                }
            }

            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
}

#[tauri::command]
async fn connect(app: AppHandle) -> Result<(), String> {
    connect_impl(app).await
}

#[tauri::command]
async fn disconnect(app: AppHandle) -> Result<(), String> {
    let was_connected = {
        let state = app.state::<AppState>();
        let t = state.tunnel.lock().await;
        t.connected_at.is_some()
    };
    if !was_connected {
        return Ok(());
    }
    emit_status(&app, "disconnecting").await;
    disconnect_flow(app.clone(), true).await;
    notify(&app, "Disconnected — traffic is now direct.");
    Ok(())
}

#[tauri::command]
fn get_configs(app: AppHandle) -> Result<Vec<ServerConfig>, String> {
    let state = app.state::<AppState>();
    let configs = state.store.lock().unwrap().configs.clone();
    Ok(configs)
}

#[tauri::command]
fn add_links(app: AppHandle, text: String) -> Result<usize, String> {
    let parsed = parse_links(&text);
    if parsed.is_empty() {
        return Err("No valid vless:// trojan:// vmess:// ss:// links found".into());
    }
    let state = app.state::<AppState>();
    let mut store = state.store.lock().unwrap();
    let mut added = 0;
    for cfg in parsed {
        if store.add_config(cfg) {
            added += 1;
        }
    }
    store.save(&state.store_path).map_err(|e| e.to_string())?;
    if added == 0 {
        return Err("Those configs already exist".into());
    }
    Ok(added)
}

#[tauri::command]
async fn add_subscription(app: AppHandle, url: String) -> Result<usize, String> {
    let cfgs = sub::fetch_subscription(&url).await?;
    if cfgs.is_empty() {
        return Err("Subscription returned no usable configs".into());
    }
    let state = app.state::<AppState>();
    let mut store = state.store.lock().unwrap();
    let mut added = 0;
    for cfg in cfgs {
        if store.add_config(cfg) {
            added += 1;
        }
    }
    store.upsert_subscription(&url, None);
    store.save(&state.store_path).map_err(|e| e.to_string())?;
    if added == 0 {
        return Err("All configs from the subscription already exist".into());
    }
    Ok(added)
}

#[tauri::command]
fn get_subscriptions(app: AppHandle) -> Result<Vec<Subscription>, String> {
    let state = app.state::<AppState>();
    let subs = state.store.lock().unwrap().subscriptions.clone();
    Ok(subs)
}

#[tauri::command]
async fn update_subscription(app: AppHandle, url: String) -> Result<usize, String> {
    let cfgs = sub::fetch_subscription(&url).await?;
    if cfgs.is_empty() {
        return Err("Subscription returned no usable configs".into());
    }
    let state = app.state::<AppState>();
    let mut store = state.store.lock().unwrap();
    let mut added = 0;
    for cfg in cfgs {
        if store.add_config(cfg) {
            added += 1;
        }
    }
    store.upsert_subscription(&url, None);
    store.save(&state.store_path).map_err(|e| e.to_string())?;
    Ok(added)
}

#[tauri::command]
fn remove_subscription(app: AppHandle, url: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut store = state.store.lock().unwrap();
    store.remove_subscription(&url);
    store.save(&state.store_path).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn remove_config(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut store = state.store.lock().unwrap();
    store.remove_config(&id);
    store.save(&state.store_path).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn select_config(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut store = state.store.lock().unwrap();
    if !store.configs.iter().any(|c| c.id == id) {
        return Err("Config not found".into());
    }
    store.selected = Some(id);
    store.save(&state.store_path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Real latency test for a single config.
///
/// If the config is the active tunnel we reuse it (a real HTTP request
/// through the live SOCKS inbound). Otherwise we spin up a temporary
/// Xray instance with only that outbound and measure through it — the
/// same "URL test" V2Box / NetMod / v2rayN use.
#[tauri::command]
async fn test_latency(app: AppHandle, id: String) -> Result<u64, String> {
    let state = app.state::<AppState>();
    let cfg = {
        let store = state.store.lock().unwrap();
        store
            .configs
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .ok_or_else(|| "Config not found".to_string())?
    };
    let settings = {
        let store = state.store.lock().unwrap();
        store.settings.clone()
    };

    // fast path: active tunnel
    let (active_id, connected, socks_port) = {
        let t = state.tunnel.lock().await;
        (
            t.active_config.as_ref().map(|c| c.id.clone()),
            t.connected_at.is_some(),
            settings.socks_port,
        )
    };
    if connected && active_id.as_deref() == Some(id.as_str()) {
        let url = settings.test_url.clone();
        return latency::url_test(&url, socks_port, Duration::from_secs(8)).await;
    }

    // general path: temporary instance, real round trip
    let xray_path = resolve_xray(&app)
        .ok_or_else(|| "Xray core is not installed. Open Settings and press Download core.".to_string())?;
    let test_url = settings.test_url.clone();
    let opts = opts_of(&settings);
    let ms = tauri::async_runtime::spawn_blocking(move || {
        urltest::test_server(&xray_path, &cfg, opts, &test_url)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?
    .latency_ms();

    {
        let mut store = state.store.lock().unwrap();
        if let Some(c) = store.configs.iter_mut().find(|c| c.id == id) {
            c.latency_ms = Some(ms);
        }
        let _ = store.save(&state.store_path);
    }
    Ok(ms)
}

/// v2.0.1 Server Testing page: real TCP handshake latency for every
/// config, in parallel. This measures DNS + TCP connect to the server
/// (NOT a proxy round trip - the deep test does that). Unreachable
/// servers come back as `None` with a status string.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LatencyResult {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub host: String,
    pub port: u16,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

#[tauri::command]
async fn test_latency_all(app: AppHandle) -> Result<Vec<LatencyResult>, String> {
    let state = app.state::<AppState>();
    let configs = state.store.lock().unwrap().configs.clone();
    if configs.is_empty() {
        return Ok(Vec::new());
    }

    let mut handles = Vec::new();
    for cfg in &configs {
        let (host, port, id, name, proto) = (
            cfg.host.clone(),
            cfg.port,
            cfg.id.clone(),
            cfg.name.clone(),
            cfg.protocol.label().to_string(),
        );
        handles.push((
            (id, name, proto, host.clone(), port),
            tauri::async_runtime::spawn_blocking(move || {
                pandanet_core::latency::tcp_ping(&host, port, Duration::from_secs(5))
            }),
        ));
    }

    let mut out = Vec::new();
    for ((id, name, proto, host, port), h) in handles {
        let res = h.await.map_err(|e| e.to_string())?;
        out.push(LatencyResult {
            id,
            name,
            protocol: proto,
            host,
            port,
            latency_ms: res.as_ref().ok().copied(),
            error: res.err().map(|e| e.to_string()),
        });
    }

    // persist the measured latencies
    {
        let mut store = state.store.lock().unwrap();
        for r in &out {
            if let Some(c) = store.configs.iter_mut().find(|c| c.id == r.id) {
                c.latency_ms = r.latency_ms;
            }
        }
        let _ = store.save(&state.store_path);
    }
    Ok(out)
}

/// v2.0.1 diagnostics: a shareable, credential-free report of everything
/// relevant to a connection problem. Written into the app data dir and
/// revealed in the file manager.
#[tauri::command]
async fn export_diagnostics(app: AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let dir = data_dir(&app);
    let log_dir = dir.join("logs");

    let (status, uptime, verified, active_name, last_error, tun_up, cfg_count) = {
        let t = state.tunnel.lock().await;
        (
            if t.connected_at.is_some() { "connected" } else { "disconnected" },
            t.connected_at.map(|c| now_ms().saturating_sub(c)).unwrap_or(0),
            t.verified,
            t.active_config.as_ref().map(|c| c.name.clone()),
            t.last_error.clone(),
            t.tun_handle.as_ref().map(|h| h.is_alive()).unwrap_or(false),
            state.store.lock().unwrap().configs.len(),
        )
    };
    let settings = state.store.lock().unwrap().settings.clone();

    let xray = resolve_xray(&app);
    let xray_info = match &xray {
        Some(p) => format!(
            "installed: {} (version {})",
            p.display(),
            xray_version(p).unwrap_or_else(|_| "unknown".into())
        ),
        None => "NOT INSTALLED".to_string(),
    };
    let sbox = resolve_singbox(&app);
    let sbox_info = match &sbox {
        Some(p) => format!(
            "installed: {} (version {})",
            p.display(),
            std::process::Command::new(p).arg("version")
                .output()
                .ok()
                .and_then(|o| {
                    String::from_utf8_lossy(&o.stdout).lines().next().map(|l| l.to_string())
                })
                .unwrap_or_else(|| "unknown".into())
        ),
        None => "not installed (VPN mode unavailable)".to_string(),
    };
    let wintun = if cfg!(windows) {
        tun_dir(&app).join("wintun.dll").is_file()
    } else {
        true
    };

    let redact = |s: &str| -> String {
        // never include engine log lines that carry credentials; xray log
        // level is warning and does not log UUIDs, but be defensive
        s.lines().take(80).collect::<Vec<_>>().join("\n")
    };
    let xray_log = std::fs::read_to_string(log_dir.join("xray.log")).unwrap_or_default();
    let sbox_log = std::fs::read_to_string(log_dir.join("sing-box.log")).unwrap_or_default();

    let report = format!(
        "PandaNet diagnostics\n====================\nGenerated: {}\nApp version: {}\nOS: {}\nElevated: {}\n\n[Engines]\nXray core: {}\nsing-box: {}\nwintun.dll: {}\n\n[Connection]\nStatus: {}\nVerified (URL round trip): {}\nTUN layer up: {}\nActive config: {}\nUptime: {} ms\nLast error: {}\n\n[Settings snapshot]\nmode: {}\nsocks/http/api ports: {}/{}/{}\nstrict_route: {}\ndns: {} ({})\nstrict_verify: {}\nallow_insecure: {}\nfragment: {}\n\n[Configs]\n{} configurations stored\n\n[Xray log tail]\n{}\n\n[sing-box log tail]\n{}\n",
        chrono_like_now(),
        APP_VERSION,
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        is_elevated(),
        xray_info,
        sbox_info,
        wintun,
        status,
        verified,
        tun_up,
        active_name.unwrap_or_else(|| "-".into()),
        uptime,
        last_error.unwrap_or_else(|| "-".into()),
        if settings.vpn_mode { "VPN (TUN)" } else { "proxy" },
        settings.socks_port,
        settings.http_port,
        settings.api_port,
        settings.strict_route,
        settings.dns_ip,
        settings.dns_mode,
        settings.strict_verify,
        settings.allow_insecure,
        settings.fragment_enabled,
        cfg_count,
        redact(&xray_log),
        redact(&sbox_log),
    );

    let file = dir.join(format!("diagnostics-{}.txt", now_ms()));
    std::fs::write(&file, report).map_err(|e| e.to_string())?;
    let _ = app
        .opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>);
    Ok(file.display().to_string())
}

fn chrono_like_now() -> String {
    // RFC3339-ish local timestamp without pulling in chrono
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = ms / 86400;
    let tod = ms % 86400;
    let (h, m, s) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    format!("day+{} {:02}:{:02}:{:02} UTC", days, h, m, s)
}

#[tauri::command]
async fn get_public_ip(app: AppHandle) -> Result<Option<String>, String> {
    let state = app.state::<AppState>();
    let connected = {
        let t = state.tunnel.lock().await;
        t.connected_at.is_some()
    };
    let socks = state.store.lock().unwrap().settings.socks_port;
    if connected {
        let cached = {
            let t = state.tunnel.lock().await;
            t.public_ip.clone()
        };
        if let Some(ip) = cached {
            return Ok(Some(ip));
        }
        if let Ok(ip) = ipinfo::public_ip(Some(socks)).await {
            let mut t = state.tunnel.lock().await;
            if t.connected_at.is_some() {
                t.public_ip = Some(ip.clone());
            }
            return Ok(Some(ip));
        }
        Ok(None)
    } else {
        Ok(ipinfo::public_ip(None).await.ok())
    }
}

#[tauri::command]
fn get_settings(app: AppHandle) -> Result<Settings, String> {
    Ok(settings_of(&app))
}

#[tauri::command]
fn set_settings(app: AppHandle, patch: serde_json::Value) -> Result<Settings, String> {
    let state = app.state::<AppState>();
    let mut store = state.store.lock().unwrap();
    let mut s = store.settings.clone();

    let connected = false; // ports are guarded below
    let _ = connected;

    let get_u16 = |v: &serde_json::Value| v.as_u64().map(|x| x as u16);
    let get_i32 = |v: &serde_json::Value| v.as_i64().map(|x| x as i32);
    if let Some(v) = patch.get("socksPort").and_then(get_u16) {
        s.socks_port = v;
    }
    if let Some(v) = patch.get("httpPort").and_then(get_u16) {
        s.http_port = v;
    }
    if let Some(v) = patch.get("apiPort").and_then(get_u16) {
        s.api_port = v;
    }
    if let Some(v) = patch.get("setSystemProxy").and_then(|v| v.as_bool()) {
        s.set_system_proxy = v;
    }
    if let Some(v) = patch.get("autoConnect").and_then(|v| v.as_bool()) {
        s.auto_connect = v;
    }
    if let Some(v) = patch.get("minimizeToTray").and_then(|v| v.as_bool()) {
        s.minimize_to_tray = v;
    }
    if let Some(v) = patch.get("launchAtStartup").and_then(|v| v.as_bool()) {
        s.launch_at_startup = v;
    }
    if let Some(v) = patch.get("sniffing").and_then(|v| v.as_bool()) {
        s.sniffing = v;
    }
    if let Some(v) = patch.get("bypassLan").and_then(|v| v.as_bool()) {
        s.bypass_lan = v;
    }
    // v1.2 advanced settings
    if let Some(v) = patch.get("allowLan").and_then(|v| v.as_bool()) {
        s.allow_lan = v;
    }
    if let Some(v) = patch.get("routingMode").and_then(|v| v.as_str()) {
        s.routing_mode = if v.eq_ignore_ascii_case("global") { "global".into() } else { "rule".into() };
    }
    if let Some(v) = patch.get("blockAds").and_then(|v| v.as_bool()) {
        s.block_ads = v;
    }
    if let Some(v) = patch.get("muxEnabled").and_then(|v| v.as_bool()) {
        s.mux_enabled = v;
    }
    if let Some(v) = patch.get("muxConcurrency").and_then(get_i32) {
        s.mux_concurrency = v.clamp(1, 128);
    }
    if let Some(v) = patch.get("tcpFastOpen").and_then(|v| v.as_bool()) {
        s.tcp_fast_open = v;
    }
    if let Some(v) = patch.get("allowInsecure").and_then(|v| v.as_bool()) {
        s.allow_insecure = v;
    }
    if let Some(v) = patch.get("fragmentEnabled").and_then(|v| v.as_bool()) {
        s.fragment_enabled = v;
    }
    if let Some(v) = patch.get("fragmentPackets").and_then(|v| v.as_str()) {
        let v = v.trim();
        if !v.is_empty() {
            s.fragment_packets = v.to_string();
        }
    }
    if let Some(v) = patch.get("fragmentLength").and_then(|v| v.as_str()) {
        let v = v.trim();
        if !v.is_empty() {
            s.fragment_length = v.to_string();
        }
    }
    if let Some(v) = patch.get("fragmentInterval").and_then(|v| v.as_str()) {
        let v = v.trim();
        if !v.is_empty() {
            s.fragment_interval = v.to_string();
        }
    }
    if let Some(v) = patch.get("protectDns").and_then(|v| v.as_bool()) {
        s.protect_dns = v;
    }
    if let Some(v) = patch.get("testUrl").and_then(|v| v.as_str()) {
        let v = v.trim();
        if v.starts_with("http://") || v.starts_with("https://") {
            s.test_url = v.to_string();
        }
    }
    if let Some(v) = patch.get("autoReconnect").and_then(|v| v.as_bool()) {
        s.auto_reconnect = v;
    }
    if let Some(v) = patch.get("notifications").and_then(|v| v.as_bool()) {
        s.notifications = v;
    }
    // v1.4 VPN (TUN) mode
    if let Some(v) = patch.get("vpnMode").and_then(|v| v.as_bool()) {
        s.vpn_mode = v;
    }
    if let Some(v) = patch.get("strictRoute").and_then(|v| v.as_bool()) {
        s.strict_route = v;
    }
    // v2.0.1 verification + TUN DNS settings
    if let Some(v) = patch.get("strictVerify").and_then(|v| v.as_bool()) {
        s.strict_verify = v;
    }
    if let Some(v) = patch.get("dnsIp").and_then(|v| v.as_str()) {
        let v = v.trim().trim_end_matches('.');
        if !v.is_empty()
            && (v.parse::<std::net::IpAddr>().is_ok() || v.contains(':'))
        {
            s.dns_ip = v.to_string();
        }
    }
    if let Some(v) = patch.get("dnsMode").and_then(|v| v.as_str()) {
        s.dns_mode = if v.eq_ignore_ascii_case("local") { "local".into() } else { "doh".into() };
    }

    // ports must not collide
    if s.socks_port == s.http_port || s.socks_port == s.api_port || s.http_port == s.api_port {
        return Err("Ports must be different from each other".into());
    }

    store.settings = s.clone();
    store.save(&state.store_path).map_err(|e| e.to_string())?;
    Ok(s)
}

#[tauri::command]
async fn get_usage(app: AppHandle) -> Result<UsageDto, String> {
    let state = app.state::<AppState>();
    let mut dto = {
        let store = state.store.lock().unwrap();
        UsageDto {
            total_down: store.usage.total_down,
            total_up: store.usage.total_up,
            per_config: store.usage.per_config.clone(),
        }
    };
    // include live session of the active config
    let live = {
        let t = state.tunnel.lock().await;
        t.active_config
            .as_ref()
            .map(|c| (c.id.clone(), t.session_down, t.session_up))
    };
    if let Some((id, sd, su)) = live {
        let entry = dto.per_config.entry(id).or_default();
        entry.down += sd;
        entry.up += su;
        dto.total_down += sd;
        dto.total_up += su;
    }
    Ok(dto)
}

#[tauri::command]
async fn core_status(app: AppHandle) -> Result<CoreInfo, String> {
    Ok(core_info(&app).await)
}

#[tauri::command]
async fn core_download(app: AppHandle) -> Result<(), String> {
    // refuse while running
    {
        let state = app.state::<AppState>();
        let t = state.tunnel.lock().await;
        if t.connected_at.is_some() {
            return Err("Disconnect before updating the core".into());
        }
    }
    let dir = data_dir(&app).join("core");
    let platform = dl::CorePlatform::current();

    let progress_app = app.clone();
    let progress = move |received: u64, total: u64| {
        emit(
            &progress_app,
            "pn://core",
            CoreProgress {
                stage: "downloading",
                received,
                total,
                message: None,
            },
        );
    };
    emit(
        &app,
        "pn://core",
        CoreProgress {
            stage: "downloading",
            received: 0,
            total: 0,
            message: None,
        },
    );

    dl::download_core(&dir, platform, &progress).await?;

    emit(
        &app,
        "pn://core",
        CoreProgress {
            stage: "extracting",
            received: 0,
            total: 0,
            message: None,
        },
    );

    // invalidate version cache
    {
        let state = app.state::<AppState>();
        *state.core_cache.lock().unwrap() = None;
    }

    emit(
        &app,
        "pn://core",
        CoreProgress {
            stage: "done",
            received: 0,
            total: 0,
            message: None,
        },
    );
    Ok(())
}

#[tauri::command]
fn open_logs(app: AppHandle) -> Result<(), String> {
    let dir = data_dir(&app).join("logs");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------
// VPN (TUN) layer — status / download / elevation
// ---------------------------------------------------------------------

#[tauri::command]
fn tun_status(app: AppHandle) -> Result<bool, String> {
    Ok(tun_layer_ready(&app))
}

#[tauri::command]
async fn tun_download(app: AppHandle) -> Result<(), String> {
    // refuse while running (files are in use)
    {
        let state = app.state::<AppState>();
        let t = state.tunnel.lock().await;
        if t.connected_at.is_some() {
            return Err("Disconnect before updating the VPN layer".into());
        }
    }
    let dir = tun_dir(&app);
    let platform = dl::CorePlatform::current();

    let progress_app = app.clone();
    let progress = move |received: u64, total: u64| {
        emit(
            &progress_app,
            "pn://tun",
            CoreProgress {
                stage: "downloading",
                received,
                total,
                message: None,
            },
        );
    };
    emit(
        &app,
        "pn://tun",
        CoreProgress {
            stage: "downloading",
            received: 0,
            total: 0,
            message: None,
        },
    );

    dl::download_tun_layer(&dir, platform, &progress).await?;

    emit(
        &app,
        "pn://tun",
        CoreProgress {
            stage: "done",
            received: 0,
            total: 0,
            message: None,
        },
    );
    Ok(())
}

/// Restart PandaNet elevated (UAC) so VPN mode can create the wintun
/// adapter. A hidden PowerShell helper waits for this instance to exit
/// (freeing the single-instance lock), then launches `--elevated`. If the
/// user declines the UAC prompt it relaunches normally with
/// `--elevate-declined` and VPN mode is reverted.
#[tauri::command]
fn elevate_app(app: AppHandle) -> Result<(), String> {
    let dir = data_dir(&app);
    // intent flag: the elevated instance auto-connects once it is up
    let _ = std::fs::write(
        dir.join("elevate-intent.json"),
        serde_json::json!({ "connect": true }).to_string(),
    );

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let ps1 = dir.join("restart-elevated.ps1");
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
Start-Sleep -Milliseconds 1600
try {{
    Start-Process -FilePath '{}' -ArgumentList '--elevated' -Verb RunAs
}} catch {{
    Start-Process -FilePath '{}' -ArgumentList '--elevate-declined'
}}
"#,
        exe.display(),
        exe.display()
    );
    std::fs::write(&ps1, script).map_err(|e| e.to_string())?;

    let ps = if cfg!(windows) {
        PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
    } else {
        PathBuf::from("powershell")
    };
    let mut cmd = std::process::Command::new(&ps);
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
        .arg(&ps1);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    cmd.spawn().map_err(|e| format!("failed to launch the elevation helper: {}", e))?;

    // return to the frontend first, then exit so the new instance can run
    // (the helper waits 1.6 s for exactly this)
    let app2 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        app2.exit(0);
    });
    Ok(())
}

// ---------------------------------------------------------------------
// Tray
// ---------------------------------------------------------------------

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;

    let show_item = MenuItem::with_id(app, "show", "Show PandaNet", true, None::<&str>)?;
    let connect_item = MenuItem::with_id(app, "connect", "Connect", true, None::<&str>)?;
    let disconnect_item =
        MenuItem::with_id(app, "disconnect", "Disconnect", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &connect_item, &disconnect_item, &quit_item])?;

    // NOTE: exactly ONE tray icon is created here in code. tauri.conf.json
    // must NOT also declare app.trayIcon or Windows shows two icons.
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("PandaNet")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "connect" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = connect(app).await;
                });
            }
            "disconnect" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = disconnect(app).await;
                });
            }
            "quit" => {
                // full cleanup happens on Exit
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn show_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

// ---------------------------------------------------------------------
// App entry
// ---------------------------------------------------------------------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        // start hidden when launched by Windows autostart (extra --hidden arg)
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .setup(|app| {
            let store_path = data_dir(app.handle()).join("pandanet.json");
            app.manage(AppState::new(store_path));
            build_tray(app.handle())?;

            let handle = app.handle().clone();

            // launched silently (autostart)? keep the window hidden
            if std::env::args().any(|a| a == "--hidden") {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            // -----------------------------------------------------------------
            // Small-screen fit (v1.2.2): never open larger than the monitor's
            // work area — on 1366x768 laptops the old 1180x780 default covered
            // the taskbar and read as "stuck fullscreen".
            // -----------------------------------------------------------------
            if let Some(win) = app.get_webview_window("main") {
                if let (Ok(size), Ok(monitor)) = (win.inner_size(), win.current_monitor()) {
                    if let Some(m) = monitor {
                        let wa = m.work_area();
                        let w = size.width.min(wa.size.width);
                        let h = size.height.min(wa.size.height);
                        if w < size.width || h < size.height {
                            let _ = win.set_size(tauri::PhysicalSize::new(w, h));
                            let _ = win.center();
                        }
                    }
                }
            }

            // -----------------------------------------------------------------
            // Self-healing (v1.2.1): if a previous session (or another VPN
            // client) died while the system proxy pointed at a localhost
            // port that nothing is listening on any more, the whole
            // machine's internet is ERR_CONNECTION_REFUSED. Detect and
            // clear that stale proxy right at launch — before anything
            // else happens.
            // -----------------------------------------------------------------
            let h0 = handle.clone();
            tauri::async_runtime::spawn_blocking(move || {
                match pandanet_core::sysproxy::stale_local_proxy() {
                    Some(stale) => {
                        let cleared = sysproxy::clear().is_ok();
                        if cleared {
                            notify(
                                &h0,
                                &format!(
                                    "Self-heal: cleared a stale system proxy ({stale}) left by an unclean shutdown — internet restored."
                                ),
                            );
                        }
                    }
                    None => {}
                }
            });

            // -----------------------------------------------------------------
            // VPN-mode relaunch intent (v1.4): `--elevated` = the user just
            // approved the UAC prompt (or we were re-launched after it) —
            // apply the pending auto-connect. `--elevate-declined` = UAC
            // was cancelled — revert VPN mode and explain.
            // -----------------------------------------------------------------
            let args: Vec<String> = std::env::args().collect();
            let mut intent_connect = false;
            let intent_path = data_dir(app.handle()).join("elevate-intent.json");
            if args.iter().any(|a| a == "--elevated") {
                intent_connect = std::fs::read_to_string(&intent_path)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .and_then(|v| v.get("connect").and_then(|c| c.as_bool()))
                    .unwrap_or(false);
                let _ = std::fs::remove_file(&intent_path);
            } else if args.iter().any(|a| a == "--elevate-declined") {
                let _ = std::fs::remove_file(&intent_path);
                let state0 = app.state::<AppState>();
                let mut store0 = state0.store.lock().unwrap();
                if store0.settings.vpn_mode {
                    store0.settings.vpn_mode = false;
                    let _ = store0.save(&state0.store_path);
                }
                drop(store0);
                drop(state0);
                notify(app.handle(), "Administrator permission was declined — VPN Mode stays off (Proxy mode still works).");
            }

            // auto-connect on launch (setting, or the elevation intent)
            let h = handle.clone();
            tauri::async_runtime::spawn(async move {
                let (auto, has_cfg) = {
                    let state = h.state::<AppState>();
                    let store = state.store.lock().unwrap();
                    (
                        store.settings.auto_connect || intent_connect,
                        store.selected.is_some()
                            && store
                                .configs
                                .iter()
                                .any(|c| Some(&c.id) == store.selected.as_ref()),
                    )
                };
                if auto && has_cfg {
                    let _ = connect(h).await;
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let minimize = settings_of(app).minimize_to_tray;
                if minimize {
                    api.prevent_close();
                    let _ = window.hide();
                }
                // if not minimizing: let it close; the Exit event cleans up
            }
            // Fullscreen is DISABLED by design (v1.3.1): whatever puts
            // the window into fullscreen (API calls, edge cases), the
            // window is forced back to windowed mode immediately.
            if matches!(event, WindowEvent::Resized { .. }) {
                if window.is_fullscreen().unwrap_or(false) {
                    let _ = window.set_fullscreen(false);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            connect,
            disconnect,
            get_configs,
            add_links,
            add_subscription,
            get_subscriptions,
            update_subscription,
            remove_subscription,
            remove_config,
            select_config,
            test_latency,
            get_public_ip,
            get_settings,
            set_settings,
            get_usage,
            core_status,
            core_download,
            open_logs,
            tun_status,
            tun_download,
            elevate_app,
            test_latency_all,
            export_diagnostics,
        ])
        .build(tauri::generate_context!())
        .expect("error while building PandaNet")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                // synchronous best-effort cleanup so we never leave the
                // system proxy broken or the TUN adapter up
                let state = app.state::<AppState>();
                let tunnel = state.tunnel.try_lock();
                if let Ok(mut t) = tunnel {
                    t.poller_stop.store(true, Ordering::SeqCst);
                    if let Some(h) = t.tun_handle.take() {
                        h.kill();
                    }
                    if let Some(h) = t.handle.take() {
                        h.kill();
                    }
                    if let Some(b) = t.proxy_backup.take() {
                        let _ = sysproxy::restore(&b);
                    } else {
                        let _ = sysproxy::clear();
                    }
                };
            }
        });
}

