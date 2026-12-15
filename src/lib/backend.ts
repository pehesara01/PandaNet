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

export type { LatencyResult };

export type Unlisten = () => void;

export interface Backend {
  kind: "tauri" | "mock";

  getState(): Promise<StateSnapshot>;
  connect(): Promise<void>;
  disconnect(): Promise<void>;

  getConfigs(): Promise<ServerConfig[]>;
  addLinks(text: string): Promise<number>;
  addSubscription(url: string): Promise<number>;
  getSubscriptions(): Promise<SubscriptionInfo[]>;
  updateSubscription(url: string): Promise<number>;
  removeSubscription(url: string): Promise<void>;
  removeConfig(id: string): Promise<void>;
  selectConfig(id: string): Promise<void>;
  testLatency(id: string): Promise<number>;

  getPublicIp(): Promise<string | null>;
  getSettings(): Promise<AppSettings>;
  setSettings(patch: Partial<AppSettings>): Promise<AppSettings>;
  getUsage(): Promise<UsageData>;

  coreStatus(): Promise<CoreInfo>;
  coreDownload(): Promise<void>;
  openLogs(): Promise<void>;
  openUrl(url: string): Promise<void>;
  setAutostart(enabled: boolean): Promise<void>;

  // v1.4 VPN (TUN) layer
  tunStatus(): Promise<boolean>;
  tunDownload(): Promise<void>;
  elevateApp(): Promise<void>;

  // v2.0.1 server testing + diagnostics
  testLatencyAll(): Promise<LatencyResult[]>;
  exportDiagnostics(): Promise<string>;

  onStatus(cb: (info: StatusInfo) => void): Promise<Unlisten>;
  onStats(cb: (stats: StatsInfo) => void): Promise<Unlisten>;
  onCoreProgress(cb: (p: CoreProgress) => void): Promise<Unlisten>;
  onTunProgress(cb: (p: CoreProgress) => void): Promise<Unlisten>;
}
