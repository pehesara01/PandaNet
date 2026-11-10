# PandaNet

**PandaNet** is a lightweight, modern Windows VPN/proxy client powered by the [Xray-core](https://github.com/XTLS/Xray-core) engine — built with C# / .NET 8 / Avalonia UI. Designed in the spirit of NetMod & v2rayN, but faster, cleaner and lighter (RAM usage ~80 MB, single ~22 MB `.exe`).

![PandaNet](src/PandaNet/Assets/logo_64.png)

## Features (v1)

| Feature | Details |
| --- | --- |
| Protocols | **VLESS** (+ XTLS / **Reality**), **VMess**, **Trojan**, **Shadowsocks** |
| Share links | Paste `vless:// vmess:// trojan:// ss://` links, or import from clipboard |
| Subscriptions | Add subscription URLs, refresh with one click |
| Ping test | TCP latency per server, color-coded; **Best Server** auto-connect |
| System proxy | Auto-sets Windows system proxy on connect, clears on disconnect |
| Local inbounds | SOCKS `127.0.0.1:10808` + HTTP `127.0.0.1:10809` (configurable) |
| Xray core manager | Auto-downloads latest core from GitHub, **Check Update** in Settings |
| Tray icon | Connect / Disconnect / Refresh / Exit from tray; close-to-tray |
| Live logs | Built-in log viewer (Xray output + app events) |
| Storage | `%APPDATA%\PandaNet\config.json` (auto-saved) |

> TUN (full system-wide VPN) mode is planned for v2 — see [ROADMAP-TUN.md](ROADMAP-TUN.md).

## Quick start (Windows)

1. Download `PandaNet-win64.zip` and extract it.
2. Run `PandaNet.exe` — on first launch it **auto-downloads the latest Xray core** (`xray.exe`) into `%APPDATA%\PandaNet\core\`.
3. Import servers:
   - paste share links into the top bar and press **Add Link**, or
   - press **Clipboard** to import links from the clipboard, or
   - open **Settings → Subscriptions** and add a subscription URL, then **Refresh Subscriptions**.
4. Select a server and press **CONNECT** (or **Best Server** after **Ping All**).
5. Browsers and most apps will follow the system proxy automatically. Non-proxy-aware apps can be pointed to `socks5://127.0.0.1:10808`.

### First launch — antivirus warning?

Single-file .NET executables are sometimes flagged by heuristic AV. The build is reproducible from source (`dotnet publish` command below) — build it yourself if you prefer.

## Build from source

Requires .NET 8 SDK.

```bash
# restore + build + tests
dotnet build PandaNet.sln -c Release
dotnet test PandaNet.sln -c Release

# publish Windows single-file exe (works from Windows; from Linux/macOS too)
dotnet publish src/PandaNet -c Release -r win-x64 --self-contained true \
  -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true \
  -p:PublishTrimmed=true -p:EnableCompressionInSingleFile=true \
  -o publish/win64
```

A GitHub Actions workflow (`.github/workflows/build.yml`) builds the Windows package automatically on every push tag.

## Architecture

```
PandaNet (Avalonia UI, MVVM)
├── ViewModels
│   ├── MainViewModel        – app state machine, commands, uptime, logs
│   ├── ServerItemViewModel  – server list item (ping, badges)
│   └── SettingsViewModel    – settings + subscriptions editor
├── Services
│   ├── ShareLinkParser      – vless/vmess/trojan/ss ⇄ ServerProfile
│   ├── ConfigGenerator      – ServerProfile → xray config.json
│   ├── XrayService          – xray.exe process lifecycle
│   ├── CoreDownloader       – GitHub release download/extract (API + fallback)
│   ├── SubscriptionService  – base64/plain subscription lists
│   ├── SystemProxy          – WinINET registry proxy + refresh
│   ├── PingService          – async TCP latency
│   └── AppData (+AppJsonContext) – JSON persistence (source-gen, trim-safe)
└── Models                   – ServerProfile, SubscriptionInfo, AppSettings
```

Tests live in `tests/PandaNet.Tests` (parsers, config generation, headless GUI smoke tests).

## Settings reference

| Setting | Default | Notes |
| --- | --- | --- |
| SOCKS / HTTP port | 10808 / 10809 | restart the connection to apply |
| Set system proxy on connect | ON | WinINET global proxy |
| Hide to tray on close | ON | X button hides the window |
| Auto core update check | ON | on startup |
| Xray log level | warning | debug / info / warning / error / none |

## Roadmap

- **v2 — TUN mode**: full system VPN (wintun + tun2socks), DNS handling — see [ROADMAP-TUN.md](ROADMAP-TUN.md)
- SSH tunnel profiles (NetMod parity)
- Routing rules UI (geoip/geosite, per-app proxy)
- Multi-language UI (Sinhala / English)
- Speed test + live traffic stats (xray stats API)

## Disclaimer

This software is a client UI for the open-source Xray-core engine. Use it only in accordance with the laws of your country and the policies of your network/provider. No servers or configurations are bundled with this project.
