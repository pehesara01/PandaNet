import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import type { Backend } from "../lib/backend";
import { MockBackend } from "../lib/mock-backend";
import { TauriBackend } from "../lib/tauri-backend";
import type {
  AppSettings,
  CoreInfo,
  ServerConfig,
  StatsInfo,
  StatusInfo,
  SubscriptionInfo,
  UsageData,
} from "../lib/types";
import { DEFAULT_SETTINGS } from "../lib/types";

export type ToastKind = "ok" | "err" | "info";
export interface Toast {
  id: number;
  kind: ToastKind;
  text: string;
}

export interface SpeedPoint {
  down: number;
  up: number;
}

interface AppCtx {
  backend: Backend;
  status: StatusInfo;
  stats: StatsInfo;
  configs: ServerConfig[];
  selectedId: string | null;
  settings: AppSettings;
  usage: UsageData;
  core: CoreInfo;
  subscriptions: SubscriptionInfo[];
  speedHistory: SpeedPoint[];
  appVersion: string;
  toasts: Toast[];
  testing: Record<string, boolean>;
  toast: (kind: ToastKind, text: string) => void;
  dismissToast: (id: number) => void;
  connect: () => Promise<void>;
  disconnect: () => Promise<void>;
  toggle: () => void;
  addLinks: (text: string) => Promise<number>;
  addSubscription: (url: string) => Promise<number>;
  updateSubscription: (url: string) => Promise<number>;
  removeSubscription: (url: string) => Promise<void>;
  removeConfig: (id: string) => Promise<void>;
  selectConfig: (id: string) => Promise<void>;
  testLatency: (id: string) => Promise<void>;
  testAll: () => Promise<void>;
  saveSettings: (patch: Partial<AppSettings>) => Promise<void>;
  coreDownload: () => Promise<void>;
  openLogs: () => Promise<void>;
  openUrl: (url: string) => Promise<void>;
  refreshCore: () => Promise<void>;
}

const Ctx = createContext<AppCtx | null>(null);

const HISTORY_LEN = 60;

export function AppProvider({ children }: { children: ReactNode }) {
  const backendRef = useRef<Backend | null>(null);
  let backend: Backend;
  if (backendRef.current) {
    backend = backendRef.current;
  } else {
    const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    backend = isTauri ? new TauriBackend() : new MockBackend();
    backendRef.current = backend;
  }

  const [status, setStatus] = useState<StatusInfo>({
    status: "disconnected",
    configId: null,
    configName: null,
    pingMs: null,
    publicIp: null,
  });
  const [stats, setStats] = useState<StatsInfo>({
    downBps: 0,
    upBps: 0,
    totalDown: 0,
    totalUp: 0,
    uptimeMs: 0,
  });
  const [configs, setConfigs] = useState<ServerConfig[]>([]);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [usage, setUsage] = useState<UsageData>({ totalDown: 0, totalUp: 0, perConfig: {} });
  const [core, setCore] = useState<CoreInfo>({ installed: false, path: null, version: null, platform: "" });
  const [subscriptions, setSubscriptions] = useState<SubscriptionInfo[]>([]);
  const [speedHistory, setSpeedHistory] = useState<SpeedPoint[]>(() => Array.from({ length: HISTORY_LEN }, () => ({ down: 0, up: 0 })));
  const [appVersion, setAppVersion] = useState("1.1.0");
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [testing, setTesting] = useState<Record<string, boolean>>({});

  const toast = useCallback((kind: ToastKind, text: string) => {
    const id = Date.now() + Math.random();
    setToasts((t) => [...t, { id, kind, text }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 4200);
  }, []);
  const dismissToast = useCallback((id: number) => {
    setToasts((t) => t.filter((x) => x.id !== id));
  }, []);

  // Initial load
  useEffect(() => {
    let alive = true;
    (async () => {
      try {
        const snap = await backend.getState();
        if (!alive) return;
        setStatus((s) => ({ ...s, status: snap.status, configId: snap.activeConfigId }));
        setSettings(snap.settings);
        setCore(snap.core);
        setAppVersion(snap.appVersion);
        const cfgs = await backend.getConfigs();
        if (!alive) return;
        setConfigs(cfgs);
        const selected = cfgs.find((c) => c.id === snap.activeConfigId) ?? null;
        setStatus((s) => ({ ...s, configName: selected?.name ?? null }));
        setUsage(await backend.getUsage());
        setSubscriptions(await backend.getSubscriptions());
      } catch (e) {
        toast("err", String((e as Error).message ?? e));
      }
    })();
    return () => {
      alive = false;
    };
  }, [backend, toast]);

  // Event subscriptions
  useEffect(() => {
    const unsubs: Promise<() => void>[] = [
      backend.onStatus((info) => {
        setStatus(info);
        if (info.status === "disconnected" || info.status === "connecting") {
          setSpeedHistory(Array.from({ length: HISTORY_LEN }, () => ({ down: 0, up: 0 })));
        }
      }),
      backend.onStats((s) => {
        setStats(s);
        setSpeedHistory((h) => [...h.slice(1), { down: s.downBps, up: s.upBps }]);
      }),
      backend.onCoreProgress((p) => {
        if (p.stage === "done") {
          backend.coreStatus().then(setCore).catch(() => {});
          toast("ok", "Xray core ready");
        } else if (p.stage === "error") {
          toast("err", `Core download failed: ${p.message ?? "unknown error"}`);
        }
      }),
    ];
    return () => {
      unsubs.forEach((u) => u.then((f) => f()).catch(() => {}));
    };
  }, [backend, toast]);

  const connect = useCallback(async () => {
    try {
      await backend.connect();
    } catch (e) {
      toast("err", String((e as Error).message ?? e));
    }
  }, [backend, toast]);

  const disconnect = useCallback(async () => {
    try {
      await backend.disconnect();
      setUsage(await backend.getUsage());
    } catch (e) {
      toast("err", String((e as Error).message ?? e));
    }
  }, [backend, toast]);

  const toggle = useCallback(() => {
    if (status.status === "connected" || status.status === "connecting") {
      void disconnect();
    } else if (status.status === "disconnected") {
      void connect();
    }
  }, [status.status, connect, disconnect]);

  const addLinks = useCallback(
    async (text: string) => {
      const added = await backend.addLinks(text);
      setConfigs(await backend.getConfigs());
      return added;
    },
    [backend],
  );

  const addSubscription = useCallback(
    async (url: string) => {
      const added = await backend.addSubscription(url);
      setConfigs(await backend.getConfigs());
      setSubscriptions(await backend.getSubscriptions());
      return added;
    },
    [backend],
  );

  const updateSubscription = useCallback(
    async (url: string) => {
      const added = await backend.updateSubscription(url);
      setConfigs(await backend.getConfigs());
      setSubscriptions(await backend.getSubscriptions());
      return added;
    },
    [backend],
  );

  const removeSubscription = useCallback(
    async (url: string) => {
      await backend.removeSubscription(url);
      setSubscriptions(await backend.getSubscriptions());
    },
    [backend],
  );

  const removeConfig = useCallback(
    async (id: string) => {
      await backend.removeConfig(id);
      setConfigs(await backend.getConfigs());
      const st = await backend.getState();
      setStatus((s) => ({ ...s, configId: st.activeConfigId }));
      setUsage(await backend.getUsage());
    },
    [backend],
  );

  const selectConfig = useCallback(
    async (id: string) => {
      await backend.selectConfig(id);
      const cfgs = await backend.getConfigs();
      setConfigs(cfgs);
      const sel = cfgs.find((c) => c.id === id) ?? null;
      setStatus((s) => ({ ...s, configId: id, configName: sel?.name ?? null }));
    },
    [backend],
  );

  const testLatency = useCallback(
    async (id: string) => {
      setTesting((t) => ({ ...t, [id]: true }));
      try {
        await backend.testLatency(id);
        setConfigs(await backend.getConfigs());
      } catch (e) {
        toast("err", `Latency test failed: ${String((e as Error).message ?? e)}`);
      } finally {
        setTesting((t) => {
          const n = { ...t };
          delete n[id];
          return n;
        });
      }
    },
    [backend, toast],
  );

  const testAll = useCallback(async () => {
    for (const c of configs) {
      setTesting((t) => ({ ...t, [c.id]: true }));
      void backend
        .testLatency(c.id)
        .then(() => backend.getConfigs())
        .then(setConfigs)
        .catch(() => {})
        .finally(() =>
          setTesting((t) => {
            const n = { ...t };
            delete n[c.id];
            return n;
          }),
        );
      await new Promise((r) => setTimeout(r, 160));
    }
  }, [backend, configs]);

  const saveSettings = useCallback(
    async (patch: Partial<AppSettings>) => {
      const next = await backend.setSettings(patch);
      setSettings(next);
    },
    [backend],
  );

  const coreDownload = useCallback(async () => {
    try {
      await backend.coreDownload();
    } catch (e) {
      toast("err", String((e as Error).message ?? e));
    }
  }, [backend, toast]);

  const openLogs = useCallback(async () => {
    try {
      await backend.openLogs();
    } catch (e) {
      toast("err", String((e as Error).message ?? e));
    }
  }, [backend, toast]);

  const openUrl = useCallback(
    async (url: string) => {
      try {
        await backend.openUrl(url);
      } catch {
        window.open(url, "_blank");
      }
    },
    [backend],
  );

  const refreshCore = useCallback(async () => {
    setCore(await backend.coreStatus());
  }, [backend]);

  const selectedId = status.configId;

  const value = useMemo<AppCtx>(
    () => ({
      backend,
      status,
      stats,
      configs,
      selectedId,
      settings,
      usage,
      core,
      subscriptions,
      speedHistory,
      appVersion,
      toasts,
      testing,
      toast,
      dismissToast,
      connect,
      disconnect,
      toggle,
      addLinks,
      addSubscription,
      updateSubscription,
      removeSubscription,
      removeConfig,
      selectConfig,
      testLatency,
      testAll,
      saveSettings,
      coreDownload,
      openLogs,
      openUrl,
      refreshCore,
    }),
    [
      backend,
      status,
      stats,
      configs,
      selectedId,
      settings,
      usage,
      core,
      subscriptions,
      speedHistory,
      appVersion,
      toasts,
      testing,
      toast,
      dismissToast,
      connect,
      disconnect,
      toggle,
      addLinks,
      addSubscription,
      updateSubscription,
      removeSubscription,
      removeConfig,
      selectConfig,
      testLatency,
      testAll,
      saveSettings,
      coreDownload,
      openLogs,
      openUrl,
      refreshCore,
    ],
  );

  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useApp(): AppCtx {
  const ctx = useContext(Ctx);
  if (!ctx) throw new Error("useApp must be used within AppProvider");
  return ctx;
}
