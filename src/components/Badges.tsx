import { Server as ServerIcon } from "lucide-react";
import { PROTOCOL_LABELS, type Protocol, type ServerConfig } from "../lib/types";

export function ProtocolBadge({ protocol }: { protocol: Protocol }) {
  return <span className={`badge ${protocol}`}>{PROTOCOL_LABELS[protocol]}</span>;
}

export function NetworkChips({ network, security }: { network: string; security: string }) {
  return (
    <>
      <span className="net-chip">{network.toUpperCase()}</span>
      {security !== "none" && <span className="net-chip sec">{security === "reality" ? "REALITY" : "TLS"}</span>}
    </>
  );
}

export function LatencyBadge({ ms, testing }: { ms: number | null; testing: boolean }) {
  if (testing) return <span className="latency-badge testing">testing…</span>;
  if (ms === null || ms === undefined) return <span className="latency-badge none">-- ms</span>;
  const cls = ms < 120 ? "good" : ms < 350 ? "mid" : "bad";
  return <span className={`latency-badge ${cls}`}>{Math.round(ms)} ms</span>;
}

export function ServerAvatar({ protocol }: { protocol: Protocol }) {
  return (
    <div className={`server-ava ${protocol}`} title={PROTOCOL_LABELS[protocol]}>
      <ServerIcon size={18} />
    </div>
  );
}

export function SelectedCheck() {
  return (
    <span className="selected-check">
      <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="3.4" strokeLinecap="round" strokeLinejoin="round">
        <path d="M20 6 9 17l-5-5" />
      </svg>
    </span>
  );
}

export function ConfigLabel({ config }: { config: ServerConfig }) {
  return (
    <span style={{ display: "inline-flex", alignItems: "center", gap: 7 }}>
      <ProtocolBadge protocol={config.protocol} />
    </span>
  );
}
