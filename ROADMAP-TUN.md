# PandaNet — v2 TUN Mode Roadmap → ✅ SHIPPED in v1.4.0

**Status: implemented.** VPN Mode (system-wide TUN) shipped in **v1.4.0** — with one
architectural upgrade over the original plan: **sing-box is the TUN layer instead of
tun2socks**, because tun2socks (xjasonlyu/gVisor) cannot answer ICMP — `ping` would
still be dead, the user's number-one complaint. sing-box 1.13+ replies to ICMP echo
requests natively (`reject` + `method: reply`), matching the NetMod experience.

## What shipped in v1.4.0

```
┌────────────┐   wintun TUN     ┌──────────────┐   SOCKS    ┌────────────┐
│  Any app   │──► "PandaNet" ──►│   sing-box   │──►10808───►│  Xray core │──► VLESS+TLS
└────────────┘   198.18.0.1/30  └──────────────┘            └────────────┘    (cert pinned)
                        ▲                          ▲                           │
                        │ auto_route + strict_route│ system proxy OFF in VPN   ▼
                        └ DNS hijack (DoH via tunnel)                  vpn server (IP excluded
                                                                    from the TUN — loop guard)
```

1. **wintun driver** (`wintun.dll`, official WireGuard build, SHA-256 pinned) — downloaded
   on first VPN-mode enable into `<data>/tun/`, next to `sing-box.exe`.
2. **sing-box** (v1.14.4, official SagerNet release) runs ONLY as the TUN→SOCKS adapter;
   the Xray engine is untouched (same binary, same configs, same cert pinning). This is
   the same architecture v2rayN uses for its TUN mode.
3. **Routing**: `auto_route` + `strict_route` (DNS-leak protection, toggleable), with the
   VPN server's IPs resolved BEFORE the routes exist and excluded via
   `route_exclude_address` — the tunnel can never route its own uplink into itself.
4. **DNS**: sing-box hijacks all port-53 traffic on the TUN and resolves via
   DNS-over-HTTPS **through the tunnel** (remote resolution — the ISP never sees a
   domain). Strategy: `ipv4_only`.
5. **ICMP**: a route rule (`network: icmp → reject method: reply`) answers ping requests,
   so `ping google.com` works in VPN mode.
6. **Elevation**: `is_elevated()` via raw Win32 token check; enabling VPN mode restarts
   the app through a hidden PowerShell helper (`--elevated`, UAC). Declining UAC relaunches
   with `--elevate-declined`, reverts to Proxy mode and explains. Elevated relaunch
   auto-connects via an intent flag.
7. **Lifecycle**: sing-box runs in the same kill-on-close Job Object as xray (no orphans,
   no stuck adapter); disconnect kills the TUN layer first so routes revert before the
   proxy is restored. A real direct URL-test through the TUN verifies the whole chain
   before "Connected" is shown.
8. **Tests**: `tunmode` unit tests + integration tests that run the REAL `sing-box check`
   against the exact generated config (strict and non-strict variants).

## Remaining ideas (future)

| Idea | Notes |
| --- | --- |
| Kill-switch (WFP firewall rule) | block non-TUN traffic while connected — v1.5 candidate |
| Fake-IP DNS | slightly faster first connections than DoH round trips |
| IPv6 TUN | current tunnel is v4-only (matches the free-net reality) |
| Elevate only a helper process | keep the main app non-admin (v2.1 idea from the original plan) |
