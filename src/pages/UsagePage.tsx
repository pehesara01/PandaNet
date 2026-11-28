import { ArrowDownToLine, ArrowUpFromLine, Gauge } from "lucide-react";
import Sparkline from "../components/Sparkline";
import { useApp } from "../state/AppContext";
import { fmtBytes, fmtDuration } from "../lib/format";

export default function UsagePage() {
  const { usage, stats, speedHistory, configs, status } = useApp();
  const selected = configs.find((c) => c.id === status.configId);

  const entries = Object.entries(usage.perConfig)
    .map(([id, v]) => {
      const cfg = configs.find((c) => c.id === id);
      return { id, name: cfg?.name ?? (id.startsWith("seed") ? id : "Deleted config"), ...v };
    })
    .filter((e) => e.down + e.up > 1024)
    .sort((a, b) => b.down + b.up - (a.down + a.up));
  const maxVal = Math.max(1, ...entries.map((e) => e.down + e.up));

  return (
    <div className="page">
      <div className="page-header">
        <div>
          <div className="page-title">Usage</div>
          <div className="page-sub">Your traffic, at a glance</div>
        </div>
      </div>

      <div className="usage-grid">
        <div className="usage-big glass">
          <div className="stat-icon down">
            <ArrowDownToLine />
          </div>
          <div>
            <div className="usage-value">{fmtBytes(usage.totalDown)}</div>
            <div className="usage-label">All-time download</div>
          </div>
        </div>
        <div className="usage-big glass">
          <div className="stat-icon up">
            <ArrowUpFromLine />
          </div>
          <div>
            <div className="usage-value">{fmtBytes(usage.totalUp)}</div>
            <div className="usage-label">All-time upload</div>
          </div>
        </div>
      </div>

      <div className="traffic-card glass" style={{ marginTop: 14 }}>
        <div className="traffic-head">
          <div className="traffic-title">
            {status.status === "connected" ? "This session" : "Session traffic"}
            {selected && status.status === "connected" ? ` · ${selected.name}` : ""}
          </div>
          <div className="traffic-legend">
            <span>
              <span className="leg-dot down" /> ↓ {fmtBytes(stats.totalDown)}
            </span>
            <span>
              <span className="leg-dot up" /> ↑ {fmtBytes(stats.totalUp)}
            </span>
            <span style={{ color: "var(--faint)" }}>⏱ {fmtDuration(stats.uptimeMs)}</span>
          </div>
        </div>
        <Sparkline history={speedHistory} height={170} />
      </div>

      <div className="section-title">Per-config usage</div>
      <div className="settings-group glass" style={{ padding: "8px 18px" }}>
        {entries.length === 0 ? (
          <div className="empty-sub" style={{ padding: "18px 0" }}>
            No usage recorded yet. Connect and browse something!
          </div>
        ) : (
          entries.map((e) => (
            <div className="per-config-row" key={e.id}>
              <div className="pc-name">{e.name}</div>
              <div className="pc-bar">
                <div className="pc-bar-fill" style={{ width: `${Math.max(2, ((e.down + e.up) / maxVal) * 100)}%` }} />
              </div>
              <div className="pc-val">↓{fmtBytes(e.down, 0)}</div>
              <div className="pc-val">↑{fmtBytes(e.up, 0)}</div>
            </div>
          ))
        )}
      </div>

      <div style={{ display: "flex", alignItems: "center", gap: 8, marginTop: 20, fontSize: 11.5, color: "var(--faint)" }}>
        <Gauge size={13} />
        Usage is measured by the mihomo engine and stored locally on this device only.
      </div>
    </div>
  );
}
