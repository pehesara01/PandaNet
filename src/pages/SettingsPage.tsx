import { useState } from "react";
import { FolderOpen, RefreshCw, Cpu, Globe2, Monitor, ShieldCheck, Power } from "lucide-react";
import Toggle from "../components/Toggle";
import { useApp } from "../state/AppContext";

export default function SettingsPage() {
  const { settings, saveSettings, core, coreDownload, openLogs, backend, toast } = useApp();
  const [dlBusy, setDlBusy] = useState(false);

  return (
    <div className="page">
      <div className="page-header">
        <div>
          <div className="page-title">Settings</div>
          <div className="page-sub">Tuned for you, stored on this device</div>
        </div>
      </div>

      {/* ---------- Engine ---------- */}
      <div className="section-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <Cpu size={15} /> Engine
      </div>
      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">
              Engine status
              <span className={`latency-badge ${core.installed ? "good" : "bad"}`}>
                {core.installed ? `v${core.version}` : "not running"}
              </span>
            </div>
            <div className="setting-desc">
              {core.installed ? (
                <>
                  <b>mihomo</b> engine (Clash.Meta core) — bundled with PandaNet. Battle-tested VLESS / REALITY / Trojan / VMess support.
                </>
              ) : (
                "The engine ships with the app and starts automatically — nothing to download."
              )}
            </div>
          </div>
          <div className="setting-control">
            <button
              className="btn btn-ghost btn-sm"
              onClick={async () => {
                setDlBusy(true);
                try {
                  await coreDownload();
                  toast("ok", "Engine restarted");
                } catch (e) {
                  toast("err", String((e as Error).message ?? e));
                } finally {
                  setDlBusy(false);
                }
              }}
              disabled={dlBusy}
            >
              {dlBusy ? <span className="spin" /> : <RefreshCw />} Restart engine
            </button>
            <button className="btn btn-ghost btn-sm" onClick={() => void openLogs()} title="Open the folder with engine logs">
              <FolderOpen /> Logs
            </button>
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
                    void saveSettings({ socksPort: v });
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
                    void saveSettings({ httpPort: v });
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
            <Toggle on={settings.setSystemProxy} onChange={(v) => void saveSettings({ setSystemProxy: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Full VPN mode (TUN)</div>
            <div className="setting-desc">
              Route every app through the tunnel — even ones that ignore proxy settings. The PandaNet service is installed automatically
              (Windows may ask for admin once).
            </div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.tunMode} onChange={(v) => void saveSettings({ tunMode: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Keep LAN traffic direct</div>
            <div className="setting-desc">Private addresses (192.168.x, 10.x, 172.16–31.x, localhost) bypass the tunnel.</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.bypassLan} onChange={(v) => void saveSettings({ bypassLan: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Traffic sniffing</div>
            <div className="setting-desc">Lets the core route by domain instead of IP. Slightly smarter routing; safe to keep on.</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.sniffing} onChange={(v) => void saveSettings({ sniffing: v })} />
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
            <div className="setting-name">Launch PandaNet at Windows startup</div>
            <div className="setting-desc">Starts quietly with your PC so the tunnel is one click away.</div>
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
            <Toggle on={settings.autoConnect} onChange={(v) => void saveSettings({ autoConnect: v })} />
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name">Keep running in tray</div>
            <div className="setting-desc">The close button hides the window instead of quitting; use the tray icon to exit.</div>
          </div>
          <div className="setting-control">
            <Toggle on={settings.minimizeToTray} onChange={(v) => void saveSettings({ minimizeToTray: v })} />
          </div>
        </div>
      </div>

      <div style={{ display: "flex", alignItems: "center", gap: 8, marginTop: 18, fontSize: 11.5, color: "var(--faint)" }}>
        <ShieldCheck size={13} />
        Settings apply instantly — no restart needed. Powered by the mihomo engine (Clash.Meta) via the Clash Verge Rev backend.
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 8, marginTop: 8, fontSize: 11.5, color: "var(--faint)" }}>
        <Power size={13} />
        {backend.kind === "mock" ? "Browser demo mode — run the Tauri app for the full experience." : "Running inside Tauri — full experience active."}
      </div>
    </div>
  );
}
