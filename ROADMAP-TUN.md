# PandaNet — v2 TUN Mode Roadmap

v1 ships SOCKS/HTTP local inbounds + Windows system proxy. Full system-wide **VPN (TUN) mode** — like NetMod's TUN — is the headline feature of v2. This document is the implementation plan.

## How TUN mode works on Windows

```
┌────────────┐   TUN device     ┌──────────────┐   SOCKS    ┌────────────┐
│  Any app   │──► (wintun.sys) ─►│  tun2socks   │──►10808───►│  Xray core │──► Server
└────────────┘   IP 10.10.0.2    └──────────────┘            └────────────┘
                        ▲                          ▲
                        │ default route → TUN      │ system proxy off
                        └ DNS (127.10.0.1) ────────┘
```

1. **wintun driver** creates a virtual NIC (`PandaNet TUN`). Requires `wintun.dll` (bundled, signed by WireGuard project).
2. **tun2socks** (single Go binary, e.g. [xjasonlyu/tun2socks](https://github.com/xjasonlyu/tun2socks) or sing-box) reads raw IP packets from the TUN device and forwards them to Xray's SOCKS inbound.
3. **Routing**: add a wider default route (e.g. `0.0.0.0/1` + `128.0.0.0/1`) via the TUN NIC with a lower metric than the physical gateway — avoids touching the original default route (safe fallback).
4. **DNS**: either (a) hijack UDP/53 inside tun2socks, or (b) ship a `mihomo/clash`-style fake-ip DNS. Recommended: option (a) + `--proxy-server` flag pointing at Xray SOCKS.
5. **Cleanup on disconnect**: remove routes, close TUN, restore DNS.

## Implementation steps

| Step | Task | Notes |
| --- | --- | --- |
| 1 | Add `TUNService` mirroring `XrayService` | launches `tun2socks.exe --device "PandaNet TUN" --proxy socks5://127.0.0.1:10808` |
| 2 | Bundle `wintun.dll` + download `tun2socks.exe` in `CoreDownloader` (asset: `tun2socks-windows-amd64.zip`) | same pattern as Xray core |
| 3 | `RouteService` — admin-required route add/remove (`route add 0.0.0.0/1 ...`) | run via `requireAdministrator` manifest or elevated helper process |
| 4 | App manifest switch: `requireAdministrator` when TUN enabled | Avalonia restarts itself elevated (`RunAs` via ShellExecute) |
| 5 | UI: mode switcher (Proxy / VPN) in header + tray menu | VPN Mode ⇄ Proxy Mode |
| 6 | Kill-switch: firewall WFP rule blocking non-TUN traffic while connected (optional) | v2.1 |
| 7 | Tests: route table snapshot/restore, DNS leak test script | extend `tests/` |

## Elevation strategy

TUN needs admin. Two options:

- **A (simple)**: whole app runs as admin when "VPN Mode" is on — `requestedExecutionLevel level="requireAdministrator"` in a second manifest build.
- **B (nicer)**: app stays non-admin; TUN actions run through a tiny elevated helper (`PandaNet.TUNHelper.exe`) launched via UAC prompt only when connecting.

Plan: start with A, move to B in v2.1.

## Why not sing-box for everything?

sing-box has native TUN + proxy protocols, but Xray stays the engine of choice for Reality/XTLS fidelity (and that's PandaNet's identity). tun2socks keeps Xray as-is and only adds the TUN layer — smaller change, same engine, NetMod-like behaviour.
