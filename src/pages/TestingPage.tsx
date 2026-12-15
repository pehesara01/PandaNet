import { useState } from "react";
import { Gauge, RefreshCw, Zap, Info, Server } from "lucide-react";
import { ProtocolBadge } from "../components/Badges";
import { useApp } from "../state/AppContext";
import type { LatencyResult } from "../lib/types";

/**
 * Server Testing (v2.0.1) — REAL measurements only, clearly labelled:
 *
 *  - "TCP handshake" = DNS + TCP connect time to the server (bypasses the
 *    tunnel). Fast, safe to run for every config in parallel. This is what
 *    "Test all" below reports.
 *  - "Tunnel test" = full HTTP round trip through a temporary engine with
 *    that single config (the same URL-test NetMod/V2Box show). Run per
 *    config from the Configs page, and for the selected server here.
 *
 * There is no such thing as a fake ping here: unreachable servers show
 * "unreachable" with the error, never a number.
 */
export default function TestingPage() {
  const { configs, selectedId, backend, testLatencyAll, toast, status } = useApp();
  const [results, setResults] = useState<LatencyResult[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [deepBusy, setDeepBusy] = useState<string | null>(null);
  const [deepMs, setDeepMs] = useState<Record<string, number | string>>({});
  const [sort, setSort] = useState<"default" | "latency">("default");

  const runAll = async () => {
    if (busy) return;
    setBusy(true);
    setResults(null);
    try {
      const r = await testLatencyAll?.();
      if (!r) throw new Error("not available in this environment");
      setResults(r);
      const ok = r.filter((x) => x.latencyMs != null).length;
      toast("ok", `TCP handshake tested — ${ok}/${r.length} reachable`);
    } catch (e) {
      toast("err", `Test failed: ${String((e as Error).message ?? e)}`);
    } finally {
      setBusy(false);
    }
  };

  const deepTest = async (id: string) => {
    if (deepBusy) return;
    setDeepBusy(id);
    try {
      const ms = await backend.testLatency(id);
      setDeepMs((m) => ({ ...m, [id]: ms }));
    } catch (e) {
      setDeepMs((m) => ({ ...m, [id]: String((e as Error).message ?? e) }));
    } finally {
      setDeepBusy(null);
    }
  };

  let rows = configs.map((c) => {
    const r = results?.find((x) => x.id === c.id) ?? null;
    return { cfg: c, res: r };
  });
  if (sort === "latency") {
    rows = rows.sort((a, b) => {
      const la = a.res?.latencyMs ?? Number.MAX_SAFE_INTEGER;
      const lb = b.res?.latencyMs ?? Number.MAX_SAFE_INTEGER;
      return la - lb;
    });
  }

  return (
    <div className="page">
      <div className="page-header">
        <div>
          <div className="page-title">Server Testing</div>
          <div className="page-sub">Real measurements — TCP handshake to every server, tunnel test per server</div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button
            className={`btn btn-sm ${sort === "latency" ? "btn-primary" : "btn-ghost"}`}
            onClick={() => setSort(sort === "latency" ? "default" : "latency")}
            disabled={!results}
            title="Order by the measured TCP handshake time"
          >
            Sort by latency
          </button>
          <button className="btn btn-primary btn-sm" onClick={() => void runAll()} disabled={busy || configs.length === 0}>
            {busy ? <span className="spin" /> : <RefreshCw />}
            {busy ? "Testing…" : "Test all (TCP)"}
          </button>
        </div>
      </div>

      <div className="settings-group glass" style={{ marginBottom: 12, padding: "10px 14px", display: "flex", gap: 10, alignItems: "flex-start" }}>
        <Info size={15} style={{ marginTop: 2, flexShrink: 0 }} />
        <div style={{ fontSize: 12.5, lineHeight: 1.5, color: "var(--dim)" }}>
          <b style={{ color: "var(--text)" }}>TCP handshake</b> = DNS + TCP connect to the server, run in parallel —
          proves the server is reachable and measures the network round trip.{" "}
          <b style={{ color: "var(--text)" }}>Tunnel test</b> = a full HTTP request through a temporary engine using
          that config (the number NetMod/V2Box show). A server can pass TCP but fail the tunnel test when its proxy
          service is down or credentials are wrong.
        </div>
      </div>

      {configs.length === 0 ? (
        <div className="settings-group glass" style={{ padding: "44px 20px", textAlign: "center" }}>
          <Server size={34} style={{ opacity: 0.35, marginBottom: 10 }} />
          <div style={{ fontWeight: 600, marginBottom: 4 }}>No servers yet</div>
          <div style={{ fontSize: 12.5, color: "var(--dim)" }}>
            Import a <b>vless://</b> / trojan:// / vmess:// / ss:// link on the Configs page first.
          </div>
        </div>
      ) : (
        <div className="settings-group glass" style={{ padding: 0, overflow: "hidden" }}>
          {rows.map(({ cfg, res }, i) => {
            const deep = deepMs[cfg.id];
            const isActive = status.configId === cfg.id && status.status === "connected";
            return (
              <div
                key={cfg.id}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 12,
                  padding: "11px 14px",
                  borderTop: i === 0 ? "none" : "1px solid var(--border)",
                }}
              >
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <span className="mono" style={{ fontSize: 12, opacity: 0.5 }}>
                      {String(i + 1).padStart(2, "0")}
                    </span>
                    <span style={{ fontWeight: 600, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                      {cfg.name}
                    </span>
                    <ProtocolBadge protocol={cfg.protocol} />
                    {selectedId === cfg.id && <span className="latency-badge good">selected</span>}
                    {isActive && <span className="latency-badge good">active</span>}
                  </div>
                  <div style={{ fontSize: 12, color: "var(--dim)", marginTop: 3 }} className="mono">
                    {cfg.host}:{cfg.port} · {cfg.network} · {cfg.security}
                  </div>
                </div>

                <div style={{ width: 150, textAlign: "right", fontSize: 12.5 }}>
                  {res ? (
                    res.latencyMs != null ? (
                      <span className="latency-badge good">
                        <Gauge size={11} style={{ marginRight: 4, verticalAlign: -1 }} />
                        {res.latencyMs} ms TCP
                      </span>
                    ) : (
                      <span className="latency-badge bad" title={res.error ?? "unreachable"}>
                        unreachable
                      </span>
                    )
                  ) : (
                    <span style={{ color: "var(--faint)", fontSize: 12 }}>not tested</span>
                  )}
                </div>

                <div style={{ width: 170, textAlign: "right", fontSize: 12.5 }}>
                  {deep !== undefined ? (
                    typeof deep === "number" ? (
                      <span className="latency-badge good">{deep} ms tunnel</span>
                    ) : (
                      <span className="latency-badge bad" title={deep} style={{ maxWidth: 160, overflow: "hidden", textOverflow: "ellipsis", display: "inline-block", verticalAlign: "bottom" }}>
                        tunnel failed
                      </span>
                    )
                  ) : deepBusy === cfg.id ? (
                    <span className="spin" style={{ display: "inline-block" }} />
                  ) : (
                    <button className="btn btn-ghost btn-sm" onClick={() => void deepTest(cfg.id)} disabled={!!deepBusy}>
                      <Zap size={11} /> Tunnel test
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
