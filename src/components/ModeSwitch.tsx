import { useState } from "react";
import { Globe, ShieldCheck, ShieldAlert, ArrowDownToLine } from "lucide-react";
import Modal from "./Modal";
import { useApp } from "../state/AppContext";

/**
 * Proxy ⇄ VPN mode segmented control.
 *
 * Proxy mode = system proxy (browsers & proxy-aware apps).
 * VPN mode   = wintun TUN adapter — EVERY app, UDP, and ping replies
 *              tunnel (needs Administrator + a one-time layer download).
 */
export default function ModeSwitch() {
  const {
    settings,
    status,
    vpnPhase,
    tunProgress,
    tunInstalled,
    elevated,
    enableVpnMode,
    disableVpnMode,
  } = useApp();
  const [confirm, setConfirm] = useState(false);

  const busy =
    vpnPhase !== "idle" ||
    status.status === "connecting" ||
    status.status === "disconnecting" ||
    status.status === "reconnecting";

  const pct =
    tunProgress && tunProgress.total > 0
      ? Math.min(100, Math.round((tunProgress.received / tunProgress.total) * 100))
      : null;

  return (
    <>
      <div className="mode-switch" role="group" aria-label="Connection mode">
        <button
          className={`mode-opt ${!settings.vpnMode ? "active" : ""}`}
          onClick={() => settings.vpnMode && !busy && void disableVpnMode()}
          disabled={busy || !settings.vpnMode}
          title="System proxy — browsers and proxy-aware apps"
        >
          <Globe size={14} />
          Proxy
        </button>
        <button
          className={`mode-opt ${settings.vpnMode ? "active" : ""}`}
          onClick={() => !settings.vpnMode && setConfirm(true)}
          disabled={busy || settings.vpnMode}
          title="System-wide VPN — every app, UDP and ping go through the tunnel"
        >
          <ShieldCheck size={14} />
          VPN
        </button>
      </div>

      {/* live phase line under the switch */}
      {vpnPhase === "downloading" && (
        <div className="mode-phase">
          <ArrowDownToLine size={13} className="spin-slow" />
          <span>Downloading the VPN layer — one time{pct !== null ? ` · ${pct}%` : "…"}</span>
          {pct !== null && (
            <span className="mode-bar">
              <span className="mode-bar-fill" style={{ width: `${pct}%` }} />
            </span>
          )}
        </div>
      )}
      {vpnPhase === "elevating" && (
        <div className="mode-phase">
          <ShieldAlert size={13} />
          <span>Accept the Windows permission prompt…</span>
        </div>
      )}
      {vpnPhase === "switching" && (
        <div className="mode-phase">
          <span className="status-dot" />
          <span>Switching mode…</span>
        </div>
      )}

      {confirm && (
        <Modal
          title="Enable VPN Mode?"
          sub="System-wide tunneling — like a real VPN"
          onClose={() => setConfirm(false)}
        >
        <div className="modal-body">
          <div className="vpn-confirm-list">
            <div className="vpn-confirm-row">
              <ShieldCheck size={15} />
              <span>
                <b>Every app</b> gets tunneled — games, messengers, CMD tools, not just browsers.
                <br />
                <span className="dim">Ping replies work too (ICMP is answered by the tunnel).</span>
              </span>
            </div>
            <div className="vpn-confirm-row">
              <ShieldAlert size={15} />
              <span>
                Needs <b>Administrator</b> — PandaNet will ask Windows for permission and restart
                itself{tunInstalled ? "" : " after a one-time ~85 MB layer download"}.
              </span>
            </div>
            {!tunInstalled && (
              <div className="vpn-confirm-row">
                <ArrowDownToLine size={15} />
                <span>
                  One-time download of the VPN engine{" "}
                  <span className="dim">(sing-box + the official WireGuard wintun driver)</span>.
                </span>
              </div>
            )}
            {elevated && (
              <div className="vpn-confirm-row ok">
                <ShieldCheck size={15} />
                <span>Already running as Administrator — no restart needed.</span>
              </div>
            )}
          </div>
          <div className="modal-actions">
            <button className="btn btn-ghost" onClick={() => setConfirm(false)}>
              Stay in Proxy mode
            </button>
            <button className="btn btn-primary" onClick={() => void enableVpnMode()}>
              <ShieldCheck size={15} />
              Enable VPN Mode
            </button>
          </div>
        </div>
        </Modal>
      )}
    </>
  );
}
