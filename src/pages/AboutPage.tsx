import { ShieldCheck, Globe2, Cpu, HeartHandshake, FileText } from "lucide-react";
import { useApp } from "../state/AppContext";
import { PROTOCOL_LABELS } from "../lib/types";

export default function AboutPage() {
  const { appVersion, core, backend, toast } = useApp();

  const openUrl = (url: string) => {
    backend
      .openUrl(url)
      .catch(() => toast("err", `Open ${url} in your browser — link copy is unavailable here`));
  };

  return (
    <div className="page">
      <div className="page-header">
        <div>
          <div className="page-title">About</div>
          <div className="page-sub">The engine inside PandaNet</div>
        </div>
      </div>

      <div className="settings-group glass" style={{ padding: "26px 22px", textAlign: "center", marginBottom: 14 }}>
        <img src="/brand/emblem.png" alt="PandaNet" style={{ width: 72, height: 72, marginBottom: 12 }} />
        <div style={{ fontSize: 22, fontWeight: 800, letterSpacing: 0.4 }}>PandaNet</div>
        <div style={{ fontSize: 12, color: "var(--dim)", marginTop: 4, letterSpacing: 1.6 }}>
          UNLIMITED FAST DATA · PREMIUM VPN CLIENT
        </div>
        <div style={{ marginTop: 14, display: "flex", justifyContent: "center", gap: 8, flexWrap: "wrap" }}>
          <span className="latency-badge good">App v{appVersion}</span>
          <span className={`latency-badge ${core.installed ? "good" : "bad"}`}>
            Xray-core {core.installed ? `v${core.version ?? "?"}` : "not installed"}
          </span>
          <span className="latency-badge">Tauri 2 · React 19</span>
        </div>
      </div>

      <div className="settings-group glass">
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name" style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <Cpu size={14} /> Engine
            </div>
            <div className="setting-desc">
              The official <b>Xray-core</b> (XTLS project) powers every tunnel: VLESS (incl. REALITY + Vision flow),
              VMess, Trojan and Shadowsocks over TCP, WebSocket, gRPC and HTTP/2 transports. In VPN mode,
              <b> sing-box</b> + the official <b>wintun</b> driver lift the tunnel to every app on the system, with
              DNS hijack, strict routing and ICMP ping replies.
            </div>
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name" style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <ShieldCheck size={14} /> Security
            </div>
            <div className="setting-desc">
              Strict TLS by default; certificates that fail verification are pinned by their real SHA-256 fingerprint
              (never a global "insecure" switch). Engine binaries are downloaded from the official releases and
              hash-checked. Updates are cryptographically signed — an unsigned or tampered package is rejected.
            </div>
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name" style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <Globe2 size={14} /> Protocols
            </div>
            <div className="setting-desc">
              {Object.values(PROTOCOL_LABELS).join(" · ")} — import via share links, subscription URLs, or pasted
              text (wrapped links rejoined automatically).
            </div>
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name" style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <FileText size={14} /> Licenses
            </div>
            <div className="setting-desc">
              PandaNet UI and integration code ship with this repository. Xray-core (AGPL-3.0), sing-box (GPL-3.0)
              and wintun (WireGuard, MIT) belong to their projects and are bundled unmodified from official releases.
            </div>
          </div>
        </div>
        <div className="setting-row">
          <div className="setting-info">
            <div className="setting-name" style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <HeartHandshake size={14} /> Project
            </div>
            <div className="setting-desc" style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button className="btn btn-ghost btn-sm" onClick={() => openUrl("https://github.com/pehesara01/PandaNet")}>
                Source repository
              </button>
              <button
                className="btn btn-ghost btn-sm"
                onClick={() => openUrl("https://github.com/pehesara01/PandaNet-Releases")}
              >
                Releases &amp; updates
              </button>
              <button className="btn btn-ghost btn-sm" onClick={() => openUrl("https://github.com/XTLS/Xray-core")}>
                Xray-core
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
