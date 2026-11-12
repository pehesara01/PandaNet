# PandaNet 🐼

**Premium VPN client for Windows — powered by the official [Xray-core](https://github.com/XTLS/Xray-core).**

React + TypeScript frontend · Tauri 2 (Rust) backend · XTLS/Xray-core engine

![PandaNet](src-tauri/icons/icon.png)

---

## ✨ Features

| | |
|---|---|
| 🔌 **One-tap connect** | Big glowing power button, animated connection states |
| 🧬 **Official Xray core** | Bundled Xray-core (XTLS) — VLESS (XTLS-Vision, REALITY), Trojan, VMess, Shadowsocks · TCP / WS / gRPC |
| 🔗 **Easy configs** | Paste `vless://` / `trojan://` / `vmess://` / `ss://` links or import a whole subscription URL |
| 📊 **Live stats** | Real-time download/upload speed graph, ping, uptime — measured by the Xray stats API |
| 🌐 **System proxy** | Auto-sets Windows proxy on connect, restores your previous settings on disconnect |
| 📈 **Usage tracking** | All-time + per-config traffic counters (stored locally only) |
| 🚀 **Latency test** | TCP ping per server, "test all" button, smart sorting |
| 📍 **Tray friendly** | Minimizes to tray, connect/disconnect from the tray menu, single-instance |
| 🎨 **Premium UI** | Dark glassmorphism, violet aurora, fully custom titlebar |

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

- 10 unit tests: link parsers (VLESS/REALITY, Trojan, VMess, SS, IPv6), subscription decoder, config shape.
- 1 integration test: boots **two real Xray processes** (client + server), pushes 10 MB through the
  full VLESS tunnel, and verifies stats counters, poller deltas, latency tests and clean shutdown.
  (Needs an `xray` binary; on Windows set `PANDANET_XRAY_BIN=path\to\xray.exe`.)

## 📝 Notes

- Windows SmartScreen may warn on first run (unsigned build): *More info → Run anyway*.
- Xray-core is licensed by the XTLS project — see https://github.com/XTLS/Xray-core.
- PandaNet branding belongs to you — this source is your client app.

---

සරල සිංහල ගයිඩ් එක: `npm install` → `npm run tauri build` → NSIS installer එක ලෑස්තියි. 
Config එකක් add කරලා power button එක ඔබන්න — ඉවරයි! 🐼
