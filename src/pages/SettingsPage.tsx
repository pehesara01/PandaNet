import { useEffect, useState } from "react";
import {
  Download,
  Stethoscope,
  RefreshCcw,
  FolderOpen,
  RefreshCw,
  Cpu,
  Globe2,
  Monitor,
  ShieldCheck,
  Power,
  Zap,
  ShieldAlert,
  Activity,
  BellRing,
  Wifi,
} from "lucide-react";
import Toggle from "../components/Toggle";
import { useApp } from "../state/AppContext";
import type { CoreProgress } from "../lib/types";

export default function SettingsPage() {
  const {
    settings,
    saveSettings,
    core,
    coreDownload,
    openLogs,
    backend,
    toast,
    elevated,
    exportDiagnostics,
    appVersion,
    tunInstalled,
    tunActive,
    vpnPhase,
    tunProgress,
    enableVpnMode,
    disableVpnMode,
  } = useApp();
  const [progress, setProgress] = useState<CoreProgress | null>(null);
  const [dlBusy, setDlBusy] = useState(false);
  const [tunDlBusy, setTunDlBusy] = useState(false);

  useEffect(() => {
    if (backend.kind !== "tauri") return;
    let un: (() => void) | null = null;
    let dead = false;
    backend.onCoreProgress((p) => setProgress(p)).then((f) => {
      if (dead) f();
      else un = f;
    });
    return () => {
      dead = true;
      un?.();
    };
  }, [backend]);

  const doDownload = async () => {
    setDlBusy(true);
    setProgress({ stage: "downloading", received: 0, total: 0, message: null });
    await coreDownload();
    setDlBusy(false);
    setProgress(null);
  };

  const doTunDownload = async () => {
    setTunDlBusy(true);
    try {
      await backend.tunDownload();
    } catch (e) {
      toast("err", `VPN layer: ${String((e as Error).message ?? e)}`);
    }
    setTunDlBusy(false);
  };

  const save = (patch: Parameters<typeof saveSettings>[0]) =>
    saveSettings(patch).catch((e) => toast("err", String((e as Error).message ?? e)));

  // ---------------- v2.0.1: signed auto-update ----------------
  type UpdateState = {
    status: "idle" | "checking" | "available" | "downloading" | "ready";
    version: string | null;
    notes: string | null;
    pct: number | null;
    received: number | null;
    total: number | null;
  };
  const [updateState, setUpdateState] = useState<UpdateState>({
    status: "idle",
    version: null,
    notes: null,
    pct: null,
    received: null,
    total: null,
  });

  const runUpdateCheck = async () => {
    if (backend.kind !== "tauri") {
      toast("info", "Updates work in the installed PandaNet app");
      return;
    }
    setUpdateState({ status: "checking", version: null, notes: null, pct: null, received: null, total: null });
    try {
      const { check } = await import("@tauri-apps/plugin-updater");
      const upd = await check();
      if (!upd) {
        setUpdateState({ status: "idle", version: null, notes: null, pct: null, received: null, total: null });
        toast("ok", "You are on the latest version");
        return;
      }
      setUpdateState({ status: "available", version: upd.version, notes: upd.body ?? null, pct: 0, received: 0, total: upd.currentVersion ? null : null });
      setUpdateState((st) => ({ ...st, status: "downloading", pct: 0 }));
      let received = 0;
      let total = 0;
      await upd.downloadAndInstall((event) => {
        switch (event.event) {
          case "Started":
            total = event.data.contentLength ?? 0;
            break;
          case "Progress":
            received += event.data.chunkLength;
            setUpdateState((st) => ({
              ...st,
              received,
              total: total || null,
              pct: total ? Math.min(100, (received / total) * 100) : null,
            }));
            break;
          case "Finished":
            setUpdateState((st) => ({ ...st, status: "ready", pct: 100 }));
            break;
        }
      });
      setUpdateState((st) => ({ ...st, status: "ready", pct: 100 }));
    } catch (e) {
      const msg = String((e as Error).message ?? e);
      setUpdateState({ status: "idle", version: null, notes: null, pct: null, received: null, total: null });
      // signature/verification failures must be loud, never silent
      toast("err", msg.toLowerCase().includes("signature") ? `Update rejected: ${msg}` : `Update check failed: ${msg}`);
    }
  };

  const relaunchApp = async () => {
    try {
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } catch (e) {
      toast("err", `Close and reopen PandaNet to finish the update (${String((e as Error).message ?? e)})`);
    }
  };

  return (
    <div className="page">
      <div className="page-header">
        <div>
          <div className="page-title">Settings</div>
          <div className="page-sub">Tuned for you, stored on this device</div>
        </div>
      </div>

      {/* ---------- Xray core ---------- */}
      <div className="section-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <Cpu size={15} /> Xray core
      </div>
      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">
              Core status
              <span className={`latency-badge ${core.installed ? "good" : "bad"}`}>
                {core.installed ? `v${core.version}` : "not installed"}
              </span>
            </div>
            <div className="setting-desc">
              {core.installed ? (
                <>
                  Official Xray-core from <b>github.com/XTLS/Xray-core</b>
                  {core.path ? (
                    <>
                      {" "}
                      ·{" "}
                      <span className="mono" style={{ wordBreak: "break-all" }} title={core.path}>
                        {core.path}
                      </span>
                    </>
                  ) : null}
                </>
              ) : (
                "Download the official Xray-core binary (~15 MB). Required before connecting."
              )}
            </div>
            {progress && progress.stage === "downloading" && (
              <>
                <div className="progress">
                  <div
                    className="progress-fill"
                    style={{ width: `${progress.total ? Math.min(100, (progress.received / progress.total) * 100) : 8}%` }}
                  />
                </div>
                <div className="progress-text">
                  {progress.total
                    ? `${(progress.received / 1048576).toFixed(1)} / ${(progress.total / 1048576).toFixed(1)} MB`
                    : "starting…"}
                </div>
              </>
            )}
            {progress && progress.stage === "extracting" && <div className="progress-text">extracting…</div>}
          </div>
          <div className="setting-control">
            <button className="btn btn-ghost btn-sm" onClick={doDownload} disabled={dlBusy}>
              {dlBusy ? <span className="spin" /> : core.installed ? <RefreshCw /> : <Download />}
              {core.installed ? "Re-download" : "Download core"}
            </button>
            <button
              className="btn btn-ghost btn-sm"
              onClick={() => void openLogs()}
              title="Open the folder with core logs"
            >
              <FolderOpen /> Logs
            </button>
          </div>
        </div>
      </div>

      {/* ---------- VPN Mode (TUN) ---------- */}
      <div className="section-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <ShieldCheck size={15} /> VPN Mode <span className="dim" style={{ fontSize: 11, fontWeight: 500 }}>(system-wide TUN)</span>
      </div>
      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">
              VPN mode
              <span className={`latency-badge ${settings.vpnMode ? "good" : ""}`}>
                {settings.vpnMode ? (tunActive ? "TUN active" : "on") : "off"}
              </span>
              {elevated && <span className="latency-badge">admin</span>}
            </div>
            <div className="setting-desc">
              Tunnels <b>every app</b> — not just browsers — through a virtual network adapter
              (wintun), exactly like NetMod. Games, CMD tools, UDP and <b>ping replies</b> all go
              through the tunnel. Needs Administrator; PandaNet restarts itself elevated on first
              enable. Proxy mode keeps working if you decline.
            </div>
          </div>
          <div className="setting-control">
            <Toggle
              on={settings.vpnMode}
              onChange={(v) => (v ? void enableVpnMode() : void disableVpnMode())}
            />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">
              VPN layer (sing-box + wintun)
              <span className={`latency-badge ${tunInstalled ? "good" : "bad"}`}>
                {tunInstalled ? "installed" : "not installed"}
              </span>
            </div>
            <div className="setting-desc">
              The system-wide tunneling engine (same open-source stack v2rayN uses for TUN mode) +
              the official WireGuard wintun driver, hash-verified. One-time ~85 MB download, cached
              forever after.
            </div>
            {tunProgress && tunProgress.stage === "downloading" && (
              <>
                <div className="progress">
                  <div
                    className="progress-fill"
                    style={{
                      width: `${tunProgress.total ? Math.min(100, (tunProgress.received / tunProgress.total) * 100) : 8}%`,
                    }}
                  />
                </div>
                <div className="progress-text">
                  {tunProgress.total
                    ? `${(tunProgress.received / 1048576).toFixed(1)} / ${(tunProgress.total / 1048576).toFixed(1)} MB`
                    : "starting…"}
                </div>
              </>
            )}
          </div>
          <div className="setting-control">
            <button className="btn btn-ghost btn-sm" onClick={doTunDownload} disabled={tunDlBusy || tunInstalled}>
              {tunDlBusy || vpnPhase === "downloading" ? <span className="spin" /> : <Download />}
              {tunInstalled ? "Installed" : "Download VPN layer"}
            </button>
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Strict routing</div>
            <div className="setting-desc">
              Blocks Windows “multihomed DNS” leaks so no plain-text query ever reaches the ISP.
              Disable only if rare setups (e.g. VirtualBox host networks) misbehave while the VPN is up.
            </div>
          </div>
          <div className="setting-control">
            <Toggle
              on={settings.strictRoute}
              onChange={(v) => void save({ strictRoute: v })}
            />
          </div>
        </div>
      </div>

      {/* ---------- Proxy ---------- */}
      <div className="section-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <Globe2 size={15} /> Proxy
      </div>
      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Routing mode</div>
            <div className="setting-desc">
              <b>Rule</b> keeps local/LAN traffic direct. <b>Global</b> sends everything through the tunnel.
            </div>
          </div>
          <div className="setting-control">
            <div className="segmented">
              <button
                className={settings.routingMode === "rule" ? "seg-btn active" : "seg-btn"}
                onClick={() => save({ routingMode: "rule" })}
              >
                Rule
              </button>
              <button
                className={settings.routingMode === "global" ? "seg-btn active" : "seg-btn"}
                onClick={() => save({ routingMode: "global" })}
              >
                Global
              </button>
            </div>
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Local ports</div>
            <div className="setting-desc">SOCKS5 and HTTP listeners on 127.0.0.1. Change if something else uses these ports.</div>
          </div>
          <div className="setting-control">
            <div className="port-field">
              <label>SOCKS</label>
              <input
                className="input input-num"
                type="number"
                min={1024}
                max={65535}
                value={settings.socksPort}
                onChange={(e) => {
                  const v = parseInt(e.target.value, 10);
                  if (!isNaN(v) && v >= 1024 && v <= 65535 && v !== settings.httpPort && v !== settings.apiPort) {
                    void save({ socksPort: v });
                  }
                }}
              />
            </div>
            <div className="port-field">
              <label>HTTP</label>
              <input
                className="input input-num"
                type="number"
                min={1024}
                max={65535}
                value={settings.httpPort}
                onChange={(e) => {
                  const v = parseInt(e.target.value, 10);
                  if (!isNaN(v) && v >= 1024 && v <= 65535 && v !== settings.socksPort && v !== settings.apiPort) {
                    void save({ httpPort: v });
                  }
                }}
              />
            </div>
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Set system proxy automatically</div>
            <div className="setting-desc">Route your whole system through the tunnel while connected (restores your old settings on disconnect).</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.setSystemProxy} onChange={(v) => void save({ setSystemProxy: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Keep LAN traffic direct</div>
            <div className="setting-desc">Private addresses (192.168.x, 10.x, 172.16–31.x, localhost) bypass the tunnel.</div>
          </div>
          <div className="setting-control">
            <Toggle
              on={settings.bypassLan}
              onChange={(v) => void save({ bypassLan: v })}
              disabled={settings.routingMode === "global"}
            />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Block ads at the core</div>
            <div className="setting-desc">Rule mode only — drops known ad domains (geosite:category-ads-all) before they load.</div>
          </div>
          <div className="setting-control">
            <Toggle
              on={settings.blockAds}
              onChange={(v) => void save({ blockAds: v })}
              disabled={settings.routingMode === "global"}
            />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">
              <Wifi size={13} style={{ verticalAlign: -2, marginRight: 4 }} />
              Allow devices on my network
            </div>
            <div className="setting-desc">
              Share the tunnel with phones/PCs on the same Wi-Fi. They connect to this computer's IP, port {settings.socksPort}.
            </div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.allowLan} onChange={(v) => void save({ allowLan: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Traffic sniffing</div>
            <div className="setting-desc">Lets the core route by domain instead of IP. Slightly smarter routing; safe to keep on.</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.sniffing} onChange={(v) => void save({ sniffing: v })} />
          </div>
        </div>
      </div>

      {/* ---------- Performance ---------- */}
      <div className="section-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <Zap size={15} /> Performance &amp; network
      </div>
      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Multiplexing (Mux)</div>
            <div className="setting-desc">
              Reuses one connection for many requests — less overhead on some servers. Automatically disabled for XTLS Vision configs (incompatible).
            </div>
          </div>
          <div className="setting-control">
            {settings.muxEnabled && (
              <div className="port-field">
                <label>Streams</label>
                <input
                  className="input input-num"
                  type="number"
                  min={1}
                  max={128}
                  value={settings.muxConcurrency}
                  onChange={(e) => {
                    const v = parseInt(e.target.value, 10);
                    if (!isNaN(v) && v >= 1 && v <= 128) void save({ muxConcurrency: v });
                  }}
                />
              </div>
            )}
            <Toggle on={settings.muxEnabled} onChange={(v) => void save({ muxEnabled: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">TCP Fast Open</div>
            <div className="setting-desc">Saves one round trip when establishing connections (needs server + network support).</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.tcpFastOpen} onChange={(v) => void save({ tcpFastOpen: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">TLS fragmentation (DPI bypass)</div>
            <div className="setting-desc">
              Splits the TLS ClientHello into small fragments — the NetMod-style trick that defeats ISP throttling/DPI blocks on TLS-based configs.
            </div>
          </div>
          <div className="setting-control">
            {settings.fragmentEnabled && (
              <div className="port-field">
                <label>Mode</label>
                <select
                  className="input select"
                  value={settings.fragmentPackets}
                  onChange={(e) => void save({ fragmentPackets: e.target.value })}
                >
                  <option value="tlshello">TLS hello</option>
                  <option value="1-3">1–3 packets</option>
                  <option value="0-100">0–100 packets</option>
                </select>
              </div>
            )}
            <Toggle on={settings.fragmentEnabled} onChange={(v) => void save({ fragmentEnabled: v })} />
          </div>
        </div>
      </div>

      {/* ---------- Security ---------- */}
      <div className="section-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <ShieldCheck size={15} /> Security &amp; DNS
      </div>
      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">DNS leak protection</div>
            <div className="setting-desc">
              Domain names travel encrypted through the tunnel and are resolved on the server side — your ISP's DNS never sees which
              sites you visit and can't block lookups.
            </div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.protectDns} onChange={(v) => void save({ protectDns: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">
              <ShieldAlert size={13} style={{ verticalAlign: -2, marginRight: 4, color: "var(--warn, #f5a623)" }} />
              Skip certificate verification
            </div>
            <div className="setting-desc">
              For servers with self-signed certificates. v1.3: PandaNet also auto-detects self-signed servers on every connect and pins
              them for you — this switch is only needed when the auto-detect can't reach the server.
            </div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.allowInsecure} onChange={(v) => void save({ allowInsecure: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">
              <Activity size={13} style={{ verticalAlign: -2, marginRight: 4 }} />
              Latency test URL
            </div>
            <div className="setting-desc">
              The endpoint used for the real URL-test ping (measured through the tunnel, like NetMod / V2Box). Must return 204/200.
            </div>
          </div>
          <div className="setting-control">
            <input
              className="input"
              style={{ width: 280 }}
              type="url"
              value={settings.testUrl}
              spellCheck={false}
              onChange={(e) => {
                const v = e.target.value.trim();
                if (v.startsWith("http://") || v.startsWith("https://")) void save({ testUrl: v });
              }}
            />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Strict tunnel verification</div>
            <div className="setting-desc">
              When on, a connection only counts as successful if a real web request passes through the tunnel.
              When off (recommended), servers that only relay specific destinations still connect — the dashboard
              shows an amber UNVERIFIED chip so you always know the real state.
            </div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.strictVerify} onChange={(v) => void save({ strictVerify: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">VPN-mode DNS</div>
            <div className="setting-desc">
              <b>Encrypted (DoH)</b> resolves every domain through the tunnel — the ISP never sees a query.
              <b> Direct (UDP)</b> is the fallback for servers that only relay port-443 traffic and drop the DoH
              endpoint: queries go to the resolver below, straight out (domains visible to the ISP, traffic still
              encrypted).
            </div>
          </div>
          <div className="setting-control" style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <select
              className="input"
              style={{ width: 150 }}
              value={settings.dnsMode}
              onChange={(e) => void save({ dnsMode: e.target.value as "doh" | "local" })}
            >
              <option value="doh">Encrypted (DoH)</option>
              <option value="local">Direct (UDP)</option>
            </select>
            <input
              className="input"
              style={{ width: 120 }}
              value={settings.dnsIp}
              spellCheck={false}
              title="Resolver / DoH server IP"
              onChange={(e) => {
                const v = e.target.value.trim();
                if (v) void save({ dnsIp: v });
              }}
            />
          </div>
        </div>
      </div>

      {/* ---------- App behaviour ---------- */}
      <div className="section-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <Monitor size={15} /> App
      </div>
      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">
              <BellRing size={13} style={{ verticalAlign: -2, marginRight: 4 }} />
              Windows notifications
            </div>
            <div className="setting-desc">Toast notification when the VPN connects, disconnects or fails.</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.notifications} onChange={(v) => void save({ notifications: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Auto-reconnect</div>
            <div className="setting-desc">If the tunnel drops, PandaNet tries to bring it back automatically (up to 5 times).</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.autoReconnect} onChange={(v) => void save({ autoReconnect: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Launch PandaNet at Windows startup</div>
            <div className="setting-desc">Starts quietly in the tray so the tunnel is one click away.</div>
          </div>
          <div className="setting-control">
            <Toggle
              on={settings.launchAtStartup}
              onChange={async (v) => {
                try {
                  await backend.setAutostart(v);
                  await saveSettings({ launchAtStartup: v });
                } catch (e) {
                  toast("err", `Could not ${v ? "enable" : "disable"} autostart: ${String((e as Error).message ?? e)}`);
                }
              }}
            />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Auto-connect on launch</div>
            <div className="setting-desc">Connect to the selected config as soon as the app starts.</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.autoConnect} onChange={(v) => void save({ autoConnect: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Keep running in tray</div>
            <div className="setting-desc">The close button hides the window instead of quitting; use the tray icon to exit.</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.minimizeToTray} onChange={(v) => void save({ minimizeToTray: v })} />
          </div>
        </div>
      </div>

      {/* ---------- Updates (v2.0.1) ---------- */}
      <div className="section-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <RefreshCcw size={15} /> Updates
      </div>
      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">
              Check for updates
              <span className="latency-badge">installed v{appVersion}</span>
            </div>
            <div className="setting-desc">
              Updates are downloaded from the public <b>PandaNet-Releases</b> repository and are cryptographically
              signed — a package without a valid signature is rejected. Your saved configs and usage statistics
              survive every update.
            </div>
            {updateState.status === "available" && updateState.version && (
              <div className="setting-desc" style={{ color: "var(--ok, #34d399)" }}>
                Update available: <b>v{updateState.version}</b>
                {updateState.notes ? <span style={{ color: "var(--dim)" }}> — {updateState.notes.slice(0, 140)}</span> : null}
              </div>
            )}
            {updateState.status === "downloading" && (
              <>
                <div className="progress">
                  <div
                    className="progress-fill"
                    style={{ width: `${updateState.pct ?? 4}%` }}
                  />
                </div>
                <div className="progress-text">
                  {updateState.received != null && updateState.total
                    ? `${(updateState.received / 1048576).toFixed(1)} / ${(updateState.total / 1048576).toFixed(1)} MB`
                    : "downloading…"}
                </div>
              </>
            )}
            {updateState.status === "ready" && (
              <div className="setting-desc" style={{ color: "var(--ok, #34d399)" }}>
                Update downloaded and verified — restart PandaNet to finish installing.
              </div>
            )}
          </div>
          <div className="setting-control">
            {updateState.status === "ready" ? (
              <button className="btn btn-primary btn-sm" onClick={() => void relaunchApp()}>
                Restart now
              </button>
            ) : (
              <button
                className="btn btn-ghost btn-sm"
                onClick={() => void runUpdateCheck()}
                disabled={updateState.status === "checking" || updateState.status === "downloading"}
              >
                {updateState.status === "checking" ? <span className="spin" /> : <RefreshCcw />}
                {updateState.status === "checking"
                  ? "Checking…"
                  : updateState.status === "downloading"
                    ? "Downloading…"
                    : "Check for updates"}
              </button>
            )}
          </div>
        </div>
      </div>

      {/* ---------- Diagnostics (v2.0.1) ---------- */}
      <div className="section-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <Stethoscope size={15} /> Diagnostics
      </div>
      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Export diagnostics report</div>
            <div className="setting-desc">
              Writes a shareable text file with the app + engine versions, connection state, settings snapshot and
              the last engine log tails — <b>credentials are never included</b>. The folder containing the report
              opens automatically.
            </div>
          </div>
          <div className="setting-control">
            <button className="btn btn-ghost btn-sm" onClick={() => void exportDiagnostics().catch((e) => toast("err", String(e)))}>
              <Stethoscope />
              Export report
            </button>
          </div>
        </div>
      </div>

      <div style={{ display: "flex", alignItems: "center", gap: 8, marginTop: 18, fontSize: 11.5, color: "var(--faint)" }}>
        <ShieldCheck size={13} />
        Settings apply instantly — no restart needed. Core engine: official Xray-core (XTLS project).
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 8, marginTop: 8, fontSize: 11.5, color: "var(--faint)" }}>
        <Power size={13} />
        {backend.kind === "mock" ? "Browser demo mode — run the Tauri app for the full experience." : "Running inside Tauri — full experience active."}
      </div>
    </div>
  );
}
