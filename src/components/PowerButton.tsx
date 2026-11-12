import { Power } from "lucide-react";
import { useApp } from "../state/AppContext";

export default function PowerButton() {
  const { status, toggle } = useApp();
  const st = status.status;

  return (
    <div
      className={`power-stage ${
        st === "connected" ? "connected" : st === "connecting" || st === "reconnecting" ? "connecting" : ""
      }`}
    >
      {/* defs for gradients used by the ring */}
      <svg width="0" height="0" style={{ position: "absolute" }} aria-hidden>
        <defs>
          <linearGradient id="ringGrad" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#60A5FA" />
            <stop offset="100%" stopColor="#2563EB" />
          </linearGradient>
          <linearGradient id="ringGradOn" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor="#34D399" />
            <stop offset="100%" stopColor="#3B82F6" />
          </linearGradient>
        </defs>
      </svg>

      <span className="power-halo" />
      <span className="power-halo" />

      <svg className="power-ring" viewBox="0 0 252 252" aria-hidden>
        <circle className="track" cx="126" cy="126" r="105" />
        <circle className="arc" cx="126" cy="126" r="105" />
      </svg>

      <button
        className="power-btn"
        onClick={toggle}
        disabled={st === "connecting" || st === "disconnecting" || st === "reconnecting"}
        aria-label={st === "connected" ? "Disconnect" : "Connect"}
      >
        <Power strokeWidth={2.2} />
      </button>
    </div>
  );
}
