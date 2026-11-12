import { useMemo, useState } from "react";
import { Plus, Link2, Rss, Trash2, Zap, ZapOff, ServerOff, MousePointerClick, RefreshCw } from "lucide-react";
import Modal from "../components/Modal";
import { LatencyBadge, NetworkChips, ProtocolBadge, ServerAvatar, SelectedCheck } from "../components/Badges";
import { useApp } from "../state/AppContext";

export default function ConfigsPage() {
  const {
    configs,
    selectedId,
    status,
    selectConfig,
    removeConfig,
    testLatency,
    testAll,
    addLinks,
    addSubscription,
    updateSubscription,
    removeSubscription,
    subscriptions,
    testing,
    toast,
  } = useApp();
  const [modalOpen, setModalOpen] = useState(false);
  const [tab, setTab] = useState<"links" | "sub">("links");
  const [linksText, setLinksText] = useState("");
  const [subUrl, setSubUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [subState, setSubState] = useState<{ kind: "idle" | "loading" | "err"; msg?: string }>({ kind: "idle" });
  const [updatingSub, setUpdatingSub] = useState<string | null>(null);

  const connected = status.status === "connected" || status.status === "connecting";
  const sorted = useMemo(
    () =>
      [...configs].sort((a, b) => {
        if (a.id === selectedId) return -1;
        if (b.id === selectedId) return 1;
        const la = a.latencyMs ?? Infinity;
        const lb = b.latencyMs ?? Infinity;
        return la - lb;
      }),
    [configs, selectedId],
  );

  const submitLinks = async () => {
    if (!linksText.trim()) return;
    setBusy(true);
    try {
      const added = await addLinks(linksText);
      if (added > 0) {
        toast("ok", `Added ${added} config${added > 1 ? "s" : ""}`);
        setLinksText("");
        setModalOpen(false);
      } else {
        toast("err", "No valid vless:// trojan:// vmess:// ss:// links found");
      }
    } catch (e) {
      toast("err", String((e as Error).message ?? e));
    } finally {
      setBusy(false);
    }
  };

  const submitSub = async () => {
    if (!subUrl.trim()) return;
    setBusy(true);
    setSubState({ kind: "loading" });
    try {
      const added = await addSubscription(subUrl.trim());
      setSubState({ kind: "idle" });
      toast("ok", `Fetched ${added} configs from subscription`);
      setSubUrl("");
      setModalOpen(false);
    } catch (e) {
      setSubState({ kind: "err", msg: String((e as Error).message ?? e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="page">
      <div className="page-header">
        <div>
          <div className="page-title">Configs</div>
          <div className="page-sub">
            {configs.length > 0
              ? `${configs.length} server${configs.length > 1 ? "s" : ""} · click a card to select`
              : "Your servers will appear here"}
          </div>
        </div>
        <div style={{ display: "flex", gap: 10 }}>
          {configs.length > 1 && (
            <button className="btn btn-ghost btn-sm" onClick={testAll} title="Real URL-test through each tunnel (like NetMod / V2Box)">
              <Zap /> Test all
            </button>
          )}
          <button className="btn btn-primary btn-sm" onClick={() => setModalOpen(true)}>
            <Plus /> Add config
          </button>
        </div>
      </div>

      {configs.length === 0 ? (
        <div className="empty-state glass" style={{ borderRadius: 22 }}>
          <div className="empty-icon">
            <ServerOff />
          </div>
          <div className="empty-title">No configs yet</div>
          <div className="empty-sub">
            Add a <code style={{ color: "var(--accent-light)" }}>vless://</code>, <code style={{ color: "var(--accent-light)" }}>trojan://</code> or{" "}
            <code style={{ color: "var(--accent-light)" }}>vmess://</code> link from your provider, or import a whole subscription.
          </div>
          <button className="btn btn-primary" onClick={() => setModalOpen(true)}>
            <Plus /> Add your first config
          </button>
        </div>
      ) : (
        <div className={`servers-grid ${connected ? "locked" : ""}`}>
          {sorted.map((c, i) => (
            <div
              key={c.id}
              className={`server-card glass ${c.id === selectedId ? "selected" : ""}`}
              style={{ animationDelay: `${Math.min(i, 8) * 45}ms` }}
              onClick={() => !connected && void selectConfig(c.id)}
              title={connected ? "Disconnect before switching configs" : "Select this config"}
            >
              <ServerAvatar protocol={c.protocol} />
              <div className="server-info">
                <div className="server-name">
                  {c.name}
                </div>
                <div className="server-host">
                  {c.host}:{c.port}
                </div>
                <div className="server-meta">
                  <ProtocolBadge protocol={c.protocol} />
                  <NetworkChips network={c.network} security={c.security} />
                </div>
              </div>
              <div className="server-actions" onClick={(e) => e.stopPropagation()}>
                <LatencyBadge ms={c.latencyMs} testing={!!testing[c.id]} />
                <button className={`icon-btn ${testing[c.id] ? "busy" : ""}`} onClick={() => void testLatency(c.id)} title="Real URL test through this tunnel">
                  <Zap />
                </button>
                <button
                  className="icon-btn danger"
                  onClick={() => {
                    if (confirm(`Delete "${c.name}"?`)) void removeConfig(c.id);
                  }}
                  title="Delete"
                >
                  <Trash2 />
                </button>
              </div>
              {c.id === selectedId && <SelectedCheck />}
            </div>
          ))}
        </div>
      )}

      {connected && (
        <div style={{ display: "flex", gap: 8, alignItems: "center", marginTop: 18, fontSize: 12, color: "var(--muted)" }}>
          <MousePointerClick size={14} />
          Disconnect first to switch to another config.
        </div>
      )}

      {subscriptions.length > 0 && (
        <>
          <div className="section-title" style={{ marginTop: 26, display: "flex", alignItems: "center", gap: 8 }}>
            <Rss size={14} /> Subscriptions
          </div>
          <div style={{ display: "grid", gap: 8 }}>
            {subscriptions.map((s) => (
              <div className="sub-row" key={s.url}>
                <Rss size={14} style={{ flexShrink: 0, color: "var(--accent-light, #60a5fa)" }} />
                <span className="sub-url" title={s.url}>
                  {s.url}
                </span>
                {s.lastUpdate && (
                  <span style={{ fontSize: 10.5, color: "var(--faint)", flexShrink: 0 }}>
                    updated {new Date(s.lastUpdate).toLocaleDateString()}
                  </span>
                )}
                <button
                  className={`icon-btn ${updatingSub === s.url ? "busy" : ""}`}
                  title="Refresh this subscription"
                  onClick={async () => {
                    setUpdatingSub(s.url);
                    try {
                      const added = await updateSubscription(s.url);
                      toast("ok", added > 0 ? `${added} new config${added > 1 ? "s" : ""} from subscription` : "Subscription is up to date");
                    } catch (e) {
                      toast("err", String((e as Error).message ?? e));
                    } finally {
                      setUpdatingSub(null);
                    }
                  }}
                >
                  {updatingSub === s.url ? <span className="spin" /> : <RefreshCw />}
                </button>
                <button
                  className="icon-btn danger"
                  title="Remove subscription"
                  onClick={() => void removeSubscription(s.url)}
                >
                  <Trash2 />
                </button>
              </div>
            ))}
          </div>
        </>
      )}

      {modalOpen && (
        <Modal
          title="Add configs"
          sub="Paste share links or import a subscription"
          onClose={() => setModalOpen(false)}
        >
          <div className="tabs">
            <button className={`tab ${tab === "links" ? "active" : ""}`} onClick={() => setTab("links")}>
              <Link2 /> Share links
            </button>
            <button className={`tab ${tab === "sub" ? "active" : ""}`} onClick={() => setTab("sub")}>
              <Rss /> Subscription
            </button>
          </div>

          {tab === "links" ? (
            <>
              <textarea
                className="input"
                value={linksText}
                onChange={(e) => setLinksText(e.target.value)}
                placeholder={"vless://uuid@vpn.example.com:443?security=tls&type=tcp#My Server\ntrojan://password@vpn.example.com:8443?security=tls&type=tcp#Trojan Server\nvmess://eyJ2IjoiMiIs..."}
                rows={7}
                autoFocus
              />
              <div className="modal-hint">
                One link per line. Supported: <code>vless://</code> (TCP / WS / gRPC / XTLS-Vision / REALITY), <code>trojan://</code>,{" "}
                <code>vmess://</code>, <code>ss://</code>
              </div>
              <div className="modal-foot">
                <button className="btn btn-ghost" onClick={() => setModalOpen(false)}>
                  Cancel
                </button>
                <button className="btn btn-primary" onClick={submitLinks} disabled={busy || !linksText.trim()}>
                  {busy ? <span className="spin" /> : <Plus />} Add configs
                </button>
              </div>
            </>
          ) : (
            <>
              <input
                className="input"
                value={subUrl}
                onChange={(e) => setSubUrl(e.target.value)}
                placeholder="https://vpn.pandanet.site/sub/your-key"
                autoFocus
              />
              {subState.kind === "loading" && (
                <div className="sub-status">
                  <span className="spin" /> Fetching subscription…
                </div>
              )}
              {subState.kind === "err" && (
                <div className="sub-status err">
                  <ZapOff size={15} /> {subState.msg}
                </div>
              )}
              <div className="modal-hint">
                A subscription URL returns a list of configs (plain text or base64). PandaNet fetches it and adds every server automatically.
              </div>
              <div className="modal-foot">
                <button className="btn btn-ghost" onClick={() => setModalOpen(false)}>
                  Cancel
                </button>
                <button className="btn btn-primary" onClick={submitSub} disabled={busy || !subUrl.trim()}>
                  {busy ? <span className="spin" /> : <Rss />} Import
                </button>
              </div>
            </>
          )}
        </Modal>
      )}
    </div>
  );
}
