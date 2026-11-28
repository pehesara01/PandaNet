import { useCallback, useEffect, useState } from "react";
import { CheckCircle2, XCircle, Info, X, Minus, Square } from "lucide-react";
import Sidebar from "./components/Sidebar";
import ConnectPage from "./pages/ConnectPage";
import ConfigsPage from "./pages/ConfigsPage";
import UsagePage from "./pages/UsagePage";
import StorePage from "./pages/StorePage";
import GuidesPage from "./pages/GuidesPage";
import SettingsPage from "./pages/SettingsPage";
import { AppProvider, useApp } from "./state/AppContext";

export type PageId = "connect" | "configs" | "usage" | "store" | "guides" | "settings";

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function Titlebar({ page }: { page: PageId }) {
  const { settings } = useApp();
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
      const un = await w.onResized(async () => {
        if (!dead) setMaximized(await w.isMaximized());
      });
      if (dead) un();
    });
    return () => {
      dead = true;
    };
  }, []);

  const titles: Record<PageId, string> = {
    connect: "Connect",
    configs: "Configs",
    usage: "Usage",
    store: "Store",
    guides: "Guides",
    settings: "Settings",
  };

  return (
    <div className="titlebar" data-tauri-drag-region>
      <div className="titlebar-drag" data-tauri-drag-region>
        <img src="/brand/favicon.png" width={16} height={16} alt="" data-tauri-drag-region />
        <span className="titlebar-title" data-tauri-drag-region>
          PandaNet — {titles[page]}
        </span>
      </div>
      <div className="titlebar-controls">
        <button className="titlebar-btn" onClick={minimize} aria-label="Minimize">
          <Minus />
        </button>
        <button className="titlebar-btn" onClick={toggleMax} aria-label="Maximize">
          {maximized ? <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2"><path d="M8 3v3a2 2 0 0 1-2 2H3M21 8h-3a2 2 0 0 1-2-2V3M3 16h3a2 2 0 0 1 2 2v3M16 21v-3a2 2 0 0 1 2-2h3" /></svg> : <Square />}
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
            {page === "usage" && <UsagePage />}
            {page === "store" && <StorePage />}
            {page === "guides" && <GuidesPage />}
            {page === "settings" && <SettingsPage />}
          </div>
        </div>
      </div>
      <Toasts />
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
