# PandaNet 🐼

**Premium VPN client for Windows — powered by the official [Xray-core](https://github.com/XTLS/Xray-core).**

React + TypeScript frontend · Tauri 2 (Rust) backend · XTLS/Xray-core engine

![PandaNet](src-tauri/icons/icon.png)

---

## ✨ Features

| | |
|---|---|
| 🔌 **One-tap connect** | Big glowing power button, animated connection states |
| 🛰️ **VPN Mode (v1.4)** | **System-wide TUN tunneling** (wintun + sing-box) — every app, UDP and even `ping` replies go through the tunnel, exactly like NetMod · UAC self-elevation · server-IP loop guard · strict-route DNS-leak protection |
| 🧬 **Official Xray core** | Bundled Xray-core (XTLS) — VLESS (XTLS-Vision, REALITY), Trojan, VMess, Shadowsocks · TCP / WS / gRPC |
| 🔗 **Easy configs** | Paste `vless://` / `trojan://` / `vmess://` / `ss://` links or import a whole subscription URL |
| 🛡️ **NetMod-parity TLS (v1.3)** | Auto certificate pinning — self-signed / SNI-fronted servers connect exactly like NetMod; valid certs stay strictly verified |
| 📊 **Live stats** | Real-time download/upload speed graph, ping, uptime — measured by the Xray stats API |
| 🌐 **System proxy** | Auto-sets Windows proxy on connect, restores your previous settings on disconnect |
| 📈 **Usage tracking** | All-time + per-config traffic counters (stored locally only) |
| 🚀 **Latency test** | Real URL-test through each tunnel, "test all" button, smart sorting |
| 🖥️ **Windowed UI** | Opens maximized · double-click titlebar to maximize/restore · copy public IP (fullscreen disabled by design) |
| 📍 **Tray friendly** | Minimizes to tray, connect/disconnect from the tray menu, single-instance |
| 🎨 **Premium UI** | Dark glassmorphism, drifting aurora, spring micro-interactions, staggered entrances, smooth spline charts |

## 🚀 Build it (Windows)

### Prerequisites (one time)

1. **Node.js 18+** — https://nodejs.org
2. **Rust (MSVC toolchain)** — https://rustup.rs
   (installer default `x86_64-pc-windows-msvc` is what you want)
3. **Visual Studio Build Tools 2022** with the *Desktop development with C++* workload
   (Rust links against the MSVC linker)
4. **WebView2 Runtime** — preinstalled on Windows 10/11; otherwise:
   https://developer.microsoft.com/microsoft-edge/webview2

### Build

```powershell
cd PandaNet
npm install          # install frontend deps
npm run tauri build  # compile + bundle the installer
```

The NSIS installer lands in:

```
src-tauri\target\release\bundle\nsis\PandaNet_1.0.0_x64-setup.exe
```

> First build takes ~5-10 minutes (Rust compiles ~400 crates).

### Dev mode

```powershell
npm run tauri dev    # desktop app with hot reload
npm run dev          # UI only in your browser (simulated backend)
```

## 🧰 How it works

```
┌────────────┐     invoke/events      ┌──────────────────┐    spawns/queries    ┌─────────────┐
│  React UI  │ ◄────────────────────► │  Tauri 2 (Rust)  │ ◄──────────────────► │  Xray-core  │
│  (Vite)    │    pn://status/stats   │  src-tauri/src   │   statsquery API     │  (official) │
└────────────┘                        └──────────────────┘                      └─────────────┘
```

- **`src-tauri/crates/pandanet-core`** — the engine (no UI deps, fully unit/integration tested):
  link parsing, Xray config generation, process supervision, traffic stats, latency tests,
  system proxy control, GitHub core downloader, JSON persistence.
- **`src-tauri/src/lib.rs`** — Tauri commands + events, tray, window management.
- **`src/`** — React frontend. `src/lib/backend.ts` auto-detects Tauri vs browser
  (browser runs a full mock simulator so designers can work without Rust).

### Where things live at runtime

| What | Path |
|---|---|
| Configs / settings / usage | `%APPDATA%\site.pandanet.desktop\pandanet.json` |
| Generated xray config | `%APPDATA%\site.pandanet.desktop\xray.json` |
| Core logs | `%APPDATA%\site.pandanet.desktop\logs\xray.log` |
| Auto-downloaded core | `%APPDATA%\site.pandanet.desktop\core\` |
| Bundled core (installer) | install dir, next to `PandaNet.exe` |

### The Xray core

- The **official release binary from `github.com/XTLS/Xray-core`** is bundled as a Tauri sidecar
  (`src-tauri/binaries/xray-x86_64-pc-windows-msvc.exe`) together with `geoip.dat` / `geosite.dat`.
- Settings → *Download core* fetches the latest official release from GitHub on demand.
- Local listeners: SOCKS5 `127.0.0.1:10808` (UDP on) + HTTP `127.0.0.1:10809`;
  traffic counters are read via Xray's own StatsService API.

## 🧪 Tests

```powershell
cd src-tauri
cargo test -p pandanet-core
```

- 39 unit tests: link parsers (VLESS/REALITY, Trojan, VMess, SS, IPv6, URI-form regression), certificate
  pinning logic, subscription decoder, proxy self-heal, config shape + all option variants.
- 6 integration tests booting **real Xray processes**, including:
  - `freenet_selfsigned_autopin_e2e` — the classic free-net setup (self-signed cert + spoofed SNI)
    connecting end-to-end with real internet traffic through the auto-pinned tunnel;
  - `vision_flow_e2e_with_real_tls` — XTLS-Vision over TLS carrying real traffic;
  - full stats/poller/latency/shutdown loop.
  (Needs an `xray` binary; on Windows set `PANDANET_XRAY_BIN=path\to\xray.exe`.)

## 📜 Changelog

- **1.4.0** — **The true VPN release.** System-wide **VPN Mode (TUN)**: a wintun virtual adapter +
  sing-box tunnel layer on top of the proven Xray engine (the same open-source stack v2rayN uses
  for TUN). Every app — games, CMD tools, UDP, and ICMP ping replies (answered by the tunnel) —
  now goes through the tunnel, not just proxy-aware browsers. One-time ~85 MB layer download
  (hash-verified wintun.dll from the WireGuard project), UAC self-elevation with graceful
  decline (falls back to Proxy mode), server-IP route exclusion so the tunnel never loops into
  itself, strict-route DNS-leak protection (toggleable), Proxy ⇄ VPN mode switch on the Connect
  page, VPN layer card in Settings. 53 tests total, including `sing-box check` validation of the
  generated TUN config against the real binary.
- **1.3.1** — **The "it just connects" release.** Wrapped-link import (links hard-wrapped over
  multiple lines by chat apps now join and import intact), fullscreen fully disabled (button
  removed, F11 blocked, window forced back to windowed), 46 tests total including a real-server
  end-to-end tunnel test.
- **1.3.0** — **The NetMod-parity release.** Auto certificate pinning (self-signed / SNI-fronted
  servers connect like NetMod on modern Xray cores that removed `allowInsecure`), AsIs routing
  (no more tunneled-DNS deadlocks on TCP-only servers), fullscreen experience (opens maximized,
  double-click titlebar, IP copy), full UI/UX motion overhaul (drifting aurora, staggered
  entrances, spring micro-interactions, smooth spline charts, animated stat counters), ESC/modal
  polish, 45 tests total.
- **1.2.1** — Self-healing stale system proxy at launch, Windows Job Object core cleanup,
  portable-sidecar resolution fix.
- **1.2.0** — Real URL-test latency, stats API dashboard, advanced settings (mux, fragment, TFO,
  routing modes), REALITY support.
- **1.0.0** — First public release.

## 📝 Notes

- Windows SmartScreen may warn on first run (unsigned build): *More info → Run anyway*.
- Xray-core is licensed by the XTLS project — see https://github.com/XTLS/Xray-core.
- PandaNet branding belongs to you — this source is your client app.

---

සරල සිංහල ගයිඩ් එක: `npm install` → `npm run tauri build` → NSIS installer එක ලෑස්තියි. 
Config එකක් add කරලා power button එක ඔබන්න — ඉවරයි! 🐼
