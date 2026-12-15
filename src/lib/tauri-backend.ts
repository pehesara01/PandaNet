import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { enable, disable } from "@tauri-apps/plugin-autostart";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Backend, Unlisten } from "./backend";
import type {
  AppSettings,
  LatencyResult,
  CoreInfo,
  CoreProgress,
  ServerConfig,
  StateSnapshot,
  StatsInfo,
  StatusInfo,
  SubscriptionInfo,
  UsageData,
} from "./types";

function unwrap<T>(p: Promise<T>): Promise<T> {
  return p.catch((e) => {
    const msg = typeof e === "string" ? e : e?.message ?? JSON.stringify(e);
    throw new Error(msg);
  });
}

export class TauriBackend implements Backend {
  kind = "tauri" as const;

  getState(): Promise<StateSnapshot> {
    return unwrap(invoke<StateSnapshot>("get_state"));
  }
  connect(): Promise<void> {
    return unwrap(invoke<void>("connect"));
  }
  disconnect(): Promise<void> {
    return unwrap(invoke<void>("disconnect"));
  }

  getConfigs(): Promise<ServerConfig[]> {
    return unwrap(invoke<ServerConfig[]>("get_configs"));
  }
  addLinks(text: string): Promise<number> {
    return unwrap(invoke<number>("add_links", { text }));
  }
  addSubscription(url: string): Promise<number> {
    return unwrap(invoke<number>("add_subscription", { url }));
  }
  getSubscriptions(): Promise<SubscriptionInfo[]> {
    return unwrap(invoke<SubscriptionInfo[]>("get_subscriptions"));
  }
  updateSubscription(url: string): Promise<number> {
    return unwrap(invoke<number>("update_subscription", { url }));
  }
  removeSubscription(url: string): Promise<void> {
    return unwrap(invoke<void>("remove_subscription", { url }));
  }
  removeConfig(id: string): Promise<void> {
    return unwrap(invoke<void>("remove_config", { id }));
  }
  selectConfig(id: string): Promise<void> {
    return unwrap(invoke<void>("select_config", { id }));
  }
  testLatency(id: string): Promise<number> {
    return unwrap(invoke<number>("test_latency", { id }));
  }

  getPublicIp(): Promise<string | null> {
    return unwrap(invoke<string | null>("get_public_ip"));
  }
  getSettings(): Promise<AppSettings> {
    return unwrap(invoke<AppSettings>("get_settings"));
  }
  setSettings(patch: Partial<AppSettings>): Promise<AppSettings> {
    return unwrap(invoke<AppSettings>("set_settings", { patch }));
  }
  getUsage(): Promise<UsageData> {
    return unwrap(invoke<UsageData>("get_usage"));
  }

  coreStatus(): Promise<CoreInfo> {
    return unwrap(invoke<CoreInfo>("core_status"));
  }
  coreDownload(): Promise<void> {
    return unwrap(invoke<void>("core_download"));
  }
  openLogs(): Promise<void> {
    return unwrap(invoke<void>("open_logs"));
  }
  openUrl(url: string): Promise<void> {
    return unwrap(openUrl(url));
  }
  async setAutostart(enabled: boolean): Promise<void> {
    return unwrap(enabled ? enable() : disable());
  }

  // v1.4 VPN (TUN) layer
  tunStatus(): Promise<boolean> {
    return unwrap(invoke<boolean>("tun_status"));
  }
  tunDownload(): Promise<void> {
    return unwrap(invoke<void>("tun_download"));
  }
  elevateApp(): Promise<void> {
    return unwrap(invoke<void>("elevate_app"));
  }

  // v2.0.1 server testing + diagnostics
  testLatencyAll(): Promise<LatencyResult[]> {
    return unwrap(invoke<LatencyResult[]>("test_latency_all"));
  }
  exportDiagnostics(): Promise<string> {
    return unwrap(invoke<string>("export_diagnostics"));
  }

  async onStatus(cb: (info: StatusInfo) => void): Promise<Unlisten> {
    const un: UnlistenFn = await listen<StatusInfo>("pn://status", (e) => cb(e.payload));
    return un;
  }
  async onStats(cb: (stats: StatsInfo) => void): Promise<Unlisten> {
    const un: UnlistenFn = await listen<StatsInfo>("pn://stats", (e) => cb(e.payload));
    return un;
  }
  async onCoreProgress(cb: (p: CoreProgress) => void): Promise<Unlisten> {
    const un: UnlistenFn = await listen<CoreProgress>("pn://core", (e) => cb(e.payload));
    return un;
  }
  async onTunProgress(cb: (p: CoreProgress) => void): Promise<Unlisten> {
    const un: UnlistenFn = await listen<CoreProgress>("pn://tun", (e) => cb(e.payload));
    return un;
  }
}
