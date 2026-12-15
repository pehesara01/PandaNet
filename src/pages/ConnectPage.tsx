import { ArrowDownToLine, ArrowUpFromLine, Activity, Clock, ChevronRight, Server, ShieldCheck } from "lucide-react";
import PowerButton from "../components/PowerButton";
import Sparkline from "../components/Sparkline";
import AnimatedNumber from "../components/AnimatedNumber";
import ModeSwitch from "../components/ModeSwitch";
import { ProtocolBadge } from "../components/Badges";
import { useApp } from "../state/AppContext";
import { fmtBytes, fmtDuration, fmtSpeed } from "../lib/format";
import type { PageId } from "../App";

export default function ConnectPage({ onNav }: { onNav: (p: PageId) => void }) {
  const { status, stats, configs, speedHistory, settings, tunActive, elevated } = useApp();
  const st = status.status;
  const selected = configs.find((c) => c.id === status.configId) ?? null;

  const statusLabel =
    st === "connected"
      ? "Connected"
      : st === "connecting"
        ? "Connecting…"
        : st === "reconnecting"
          ? "Reconnecting…"
          : st === "disconnecting"
            ? "Disconnecting…"
            : "Not connected";

  return (
    <div className="page">
      <div className="connect-wrap">
        <div className={`status-pill ${st}`}>
          <span className="status-dot" />
          {statusLabel}
          {st === "connected" && status.verified === false && (
            <span
              className="vpn-chip"
              style={{ background: "rgba(251,191,36,.14)", borderColor: "rgba(251,191,36,.35)", color: "#fcd34d" }}
              title="The engine is up and serving, but no test URL passed through the tunnel — typical for servers that only relay specific destinations. Traffic to allowed hosts still works."
            >
              UNVERIFIED
            </span>
          )}
          {tunActive && st === "connected" && (
            <span className="vpn-chip" title="System-wide VPN — every app is tunneled">
              <ShieldCheck size={11} />
              VPN
            </span>
          )}
          {elevated && (
            <span className="admin-chip" title="Running as Administrator (VPN mode requirement)">
              ADMIN
            </span>
          )}
          {st === "connected" && status.publicIp && <span style={{ color: "var(--faint)" }}>· {status.publicIp}</span>}
        </div>

        <ModeSwitch />

        <PowerButton />

        <div className="power-hint">
          {st === "connected" ? (
            tunActive ? (
              <>
                System-wide VPN active <span className="hint-dot" /> every app is tunneled
              </>
            ) : (
              <>
                Secure tunnel active <span className="hint-dot" /> proxy mode
              </>
            )
          ) : st === "connecting" ? (
            settings.vpnMode
              ? "Starting core · raising the system-wide VPN…"
              : "Starting core · verifying real traffic…"
          ) : st === "reconnecting" ? (
            "Tunnel dropped — bringing it back…"
          ) : st === "disconnecting" ? (
            "Closing tunnel…"
          ) : (
            "Tap to connect"
          )}
        </div>

        {selected ? (
          <button className="config-chip" onClick={() => onNav("configs")} title="Choose another config">
            <span className="config-chip-icon">
              <Server />
            </span>
            <span style={{ textAlign: "left" }}>
              <div className="config-chip-name">{selected.name}</div>
              <div className="config-chip-host">
                {selected.host}:{selected.port}
              </div>
            </span>
            <ProtocolBadge protocol={selected.protocol} />
            <ChevronRight size={16} className="chev" />
          </button>
        ) : (
          <button className="config-chip" onClick={() => onNav("configs")}>
            <span className="config-chip-icon">
              <Server />
            </span>
            <span style={{ textAlign: "left" }}>
              <div className="config-chip-name">No config selected</div>
              <div className="config-chip-host">Add a config to get started</div>
            </span>
            <ChevronRight size={16} className="chev" />
          </button>
        )}

        <div className="stats-grid">
          <div className="stat-card glass">
            <div className="stat-icon down">
              <ArrowDownToLine />
            </div>
            <div>
              <div className="stat-value">
                <AnimatedNumber value={stats.downBps} format={fmtSpeed} />
              </div>
              <div className="stat-label">Download</div>
            </div>
          </div>
          <div className="stat-card glass">
            <div className="stat-icon up">
              <ArrowUpFromLine />
            </div>
            <div>
              <div className="stat-value">
                <AnimatedNumber value={stats.upBps} format={fmtSpeed} />
              </div>
              <div className="stat-label">Upload</div>
            </div>
          </div>
          <div className="stat-card glass">
            <div className="stat-icon ping">
              <Activity />
            </div>
            <div>
              <div className="stat-value">
                <AnimatedNumber
                  value={status.pingMs ?? 0}
                  format={(v) => (status.pingMs !== null ? `${Math.round(v)} ms` : "-- ms")}
                />
              </div>
              <div className="stat-label" title="Real URL test through the tunnel">Latency</div>
            </div>
          </div>
          <div className="stat-card glass">
            <div className="stat-icon time">
              <Clock />
            </div>
            <div>
              <div className="stat-value">
                <AnimatedNumber
                  value={Math.floor(stats.uptimeMs / 1000)}
                  format={(v) => (v > 0 ? fmtDuration(v * 1000) : "--:--:--")}
                  duration={280}
                />
              </div>
              <div className="stat-label">Uptime</div>
            </div>
          </div>
        </div>

        <div className="traffic-card glass">
          <div className="traffic-head">
            <div className="traffic-title">Live traffic</div>
            <div className="traffic-legend">
              <span>
                <span className="leg-dot down" /> Down {fmtSpeed(stats.downBps)}
              </span>
              <span>
                <span className="leg-dot up" /> Up {fmtSpeed(stats.upBps)}
              </span>
            </div>
          </div>
          <Sparkline history={speedHistory} height={150} />
          {st !== "connected" && (
            <div className="traffic-empty">Connect to see live traffic</div>
          )}
          <div style={{ display: "flex", justifyContent: "space-between", marginTop: 10, fontSize: 11, color: "var(--faint)" }}>
            <span>Session total ↓ {fmtBytes(stats.totalDown)}</span>
            <span>Session total ↑ {fmtBytes(stats.totalUp)}</span>
          </div>
        </div>
      </div>
    </div>
  );
}
