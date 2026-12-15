import { Zap, BookOpen, Settings as SettingsIcon, Store, BarChart3, ListChecks, ShieldCheck, Gauge, Info } from "lucide-react";
import { useApp } from "../state/AppContext";
import type { PageId } from "../App";

const NAV: { id: PageId; label: string; icon: typeof Zap }[] = [
  { id: "connect", label: "Connect", icon: Zap },
  { id: "configs", label: "Configs", icon: ListChecks },
  { id: "testing", label: "Testing", icon: Gauge },
  { id: "usage", label: "Usage", icon: BarChart3 },
  { id: "store", label: "Store", icon: Store },
  { id: "guides", label: "Guides", icon: BookOpen },
  { id: "settings", label: "Settings", icon: SettingsIcon },
  { id: "about", label: "About", icon: Info },
];

export default function Sidebar({ page, onNav }: { page: PageId; onNav: (p: PageId) => void }) {
  const { core, configs, appVersion, status } = useApp();
  const connected = status.status === "connected";

  return (
    <aside className="sidebar">
      <div className="logo-row">
        <img className="logo-mark" src="/brand/emblem.png" alt="PandaNet" />
        <div>
          <div className="logo-name">PandaNet</div>
          <div className="logo-sub">UNLIMITED FAST DATA</div>
        </div>
      </div>

      {NAV.map(({ id, label, icon: Icon }) => (
        <button key={id} className={`nav-item ${page === id ? "active" : ""}`} onClick={() => onNav(id)}>
          <Icon />
          {label}
          {id === "configs" && configs.length > 0 && <span className="nav-badge">{configs.length}</span>}
          {id === "connect" && connected && (
            <span className="nav-badge" style={{ background: "rgba(52,211,153,.15)", color: "#6ee7b7", borderColor: "rgba(52,211,153,.3)" }}>
              ON
            </span>
          )}
        </button>
      ))}

      <div className="sidebar-spacer" />

      <div className="sidebar-footer">
        <div className={`core-chip ${core.installed ? "ok" : "bad"}`}>
          <span className="mini-dot" />
          <span>
            Xray core <b>{core.installed ? `v${core.version ?? "?"}` : "not installed"}</b>
          </span>
        </div>
        <div className="version-line">
          <span>PandaNet v{appVersion}</span>
          <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
            <ShieldCheck size={11} /> XTLS
          </span>
        </div>
      </div>
    </aside>
  );
}
