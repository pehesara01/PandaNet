import { useCallback, useEffect, useState } from "react";
import { CheckCircle2, XCircle, Info, X, Minus, Square, Copy, ShieldAlert, ShieldCheck, Globe } from "lucide-react";
import Sidebar from "./components/Sidebar";
import ConnectPage from "./pages/ConnectPage";
import ConfigsPage from "./pages/ConfigsPage";
import UsagePage from "./pages/UsagePage";
import StorePage from "./pages/StorePage";
import GuidesPage from "./pages/GuidesPage";
import SettingsPage from "./pages/SettingsPage";
import TestingPage from "./pages/TestingPage";
import AboutPage from "./pages/AboutPage";
import Modal from "./components/Modal";
import { AppProvider, useApp } from "./state/AppContext";

export type PageId = "connect" | "configs" | "testing" | "usage" | "store" | "guides" | "settings" | "about";

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function Titlebar({ page }: { page: PageId }) {
  const { settings, toast, status } = useApp();
  const [maximized, setMaximized] = useState(false);

  const minimize = useCallback(async () => {
    if (isTauri) {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().minimize();
    }
  }, []);

  const toggleMax = useCallback(async () => {
    if (isTauri) {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().toggleMaximize();
    }
  }, []);

  const close = useCallback(async () => {
    if (isTauri) {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      if (settings.minimizeToTray) {
        await getCurrentWindow().hide();
      } else {
        await getCurrentWindow().close();
      }
    }
  }, [settings.minimizeToTray]);

  useEffect(() => {
    if (!isTauri) return;
    let dead = false;
    import("@tauri-apps/api/window").then(async ({ getCurrentWindow }) => {
      const w = getCurrentWindow();
      const un1 = await w.onResized(async () => {
        if (!dead) setMaximized(await w.isMaximized());
      });
      // Fullscreen is DISABLED by design: swallow F11 so the webview
      // never enters fullscreen mode (windowed app only).
      const onKey = (e: KeyboardEvent) => {
        if (e.key === "F11") {
          e.preventDefault();
          e.stopPropagation();
        }
      };
      window.addEventListener("keydown", onKey, true);
      if (dead) {
        un1();
        window.removeEventListener("keydown", onKey, true);
      }
      return () => {
        window.removeEventListener("keydown", onKey, true);
      };
    });
    return () => {
      dead = true;
    };
  }, []);

  const copyIp = useCallback(() => {
    if (status.publicIp) {
      void navigator.clipboard?.writeText(status.publicIp);
      toast("ok", `IP copied — ${status.publicIp}`);
    }
  }, [toast, status.publicIp]);

  const titles: Record<PageId, string> = {
    testing: "Server Testing",
    about: "About",
    connect: "Connect",
    configs: "Configs",
    usage: "Usage",
    store: "Store",
    guides: "Guides",
    settings: "Settings",
  };

  return (
    <div className="titlebar" data-tauri-drag-region>
      <div
        className="titlebar-drag"
        data-tauri-drag-region
        onDoubleClick={toggleMax}
        title="Double-click to maximize / restore"
      >
        <img src="/brand/favicon.png" width={16} height={16} alt="" data-tauri-drag-region />
        <span className="titlebar-title" data-tauri-drag-region>
          PandaNet — {titles[page]}
        </span>
        {status.status === "connected" && status.publicIp && (
          <button
            className="titlebar-ip"
            onClick={copyIp}
            title="Copy public IP"
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 5,
              fontSize: 10.5,
              fontFamily: "var(--mono)",
              color: "var(--faint)",
              padding: "3px 8px",
              borderRadius: 7,
              border: "1px solid var(--stroke)",
              background: "rgba(255,255,255,0.03)",
              cursor: "pointer",
            }}
          >
            <Copy size={10} />
            {status.publicIp}
          </button>
        )}
      </div>
      <div className="titlebar-controls">
        <button className="titlebar-btn" onClick={minimize} aria-label="Minimize">
          <Minus />
        </button>
        <button className="titlebar-btn" onClick={toggleMax} aria-label="Maximize / Restore">
          {maximized ? (
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
              <path d="M8 3v3a2 2 0 0 1-2 2H3M21 8h-3a2 2 0 0 1-2-2V3M3 16h3a2 2 0 0 1 2 2v3M16 21v-3a2 2 0 0 1 2-2h3" />
            </svg>
          ) : (
            <Square />
          )}
        </button>
        <button className="titlebar-btn close" onClick={close} aria-label="Close">
          <X />
        </button>
      </div>
    </div>
  );
}

function Toasts() {
  const { toasts, dismissToast } = useApp();
  return (
    <div className="toast-wrap">
      {toasts.map((t) => (
        <div key={t.id} className={`toast ${t.kind}`}>
          {t.kind === "ok" ? <CheckCircle2 /> : t.kind === "err" ? <XCircle /> : <Info />}
          <span>{t.text}</span>
          <button onClick={() => dismissToast(t.id)} style={{ marginLeft: 4, color: "var(--faint)", display: "flex" }}>
            <X size={13} />
          </button>
        </div>
      ))}
    </div>
  );
}

/** Global prompt: shown when a connect attempt hit VPN mode without admin. */
function ElevateModal() {
  const { elevatePrompt, setElevatePrompt, enableVpnMode, disableVpnMode, tunInstalled } = useApp();
  if (!elevatePrompt) return null;
  return (
    <Modal
      title="Administrator access needed"
      sub="VPN Mode creates a system-wide virtual network adapter"
      onClose={() => setElevatePrompt(false)}
    >
      <div className="modal-body">
        <div className="vpn-confirm-list">
          <div className="vpn-confirm-row">
            <ShieldAlert size={15} />
            <span>
              Windows requires Administrator rights to create the VPN adapter (wintun) and route all
              traffic through it. PandaNet will restart itself with higher privileges and reconnect
              automatically{tunInstalled ? "" : " after the one-time VPN layer download"}.
            </span>
          </div>
          <div className="vpn-confirm-row">
            <Globe size={15} />
            <span>
              Prefer not to? <b>Proxy mode</b> keeps working exactly as before — browsers and
              proxy-aware apps only.
            </span>
          </div>
        </div>
        <div className="modal-actions">
          <button className="btn btn-ghost" onClick={() => void disableVpnMode()}>
            Use Proxy mode instead
          </button>
          <button className="btn btn-primary" onClick={() => void enableVpnMode()}>
            <ShieldCheck size={15} />
            Restart as Administrator
          </button>
        </div>
      </div>
    </Modal>
  );
}

function Shell() {
  const [page, setPage] = useState<PageId>("connect");

  // Auto-connect after launch if enabled
  const { settings, connect, status, configs } = useApp();
  const autoTried = useState({ v: false })[0];
  useEffect(() => {
    if (!autoTried.v && settings.autoConnect && configs.length > 0 && status.status === "disconnected") {
      autoTried.v = true;
      void connect();
    }
  }, [autoTried, settings.autoConnect, configs.length, status.status, connect]);

  return (
    <>
      <div className="app-aurora" />
      <div className="app-shell">
        <Sidebar page={page} onNav={setPage} />
        <div className="main-area">
          <Titlebar page={page} />
          <div className="page-scroll" key={page}>
            {page === "connect" && <ConnectPage onNav={setPage} />}
            {page === "configs" && <ConfigsPage />}
            {page === "testing" && <TestingPage />}
            {page === "about" && <AboutPage />}
            {page === "usage" && <UsagePage />}
            {page === "store" && <StorePage />}
            {page === "guides" && <GuidesPage />}
            {page === "settings" && <SettingsPage />}
          </div>
        </div>
      </div>
      <Toasts />
      <ElevateModal />
    </>
  );
}

export default function App() {
  return (
    <AppProvider>
      <Shell />
    </AppProvider>
  );
}
