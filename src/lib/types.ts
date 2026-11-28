export type Protocol =
  | "vless"
  | "trojan"
  | "vmess"
  | "shadowsocks"
  | "hysteria2"
  | "tuic"
  | "anytls"
  | "wireguard"
  | "ssh"
  | "socks5"
  | "http";

export interface ServerConfig {
  id: string;
  name: string;
  protocol: Protocol;
  host: string;
  port: number;
  network: string; // tcp | ws | grpc
  security: string; // tls | reality | none
  sni: string | null;
  addedAt: number;
  latencyMs: number | null;
}

export type ConnStatus = "disconnected" | "connecting" | "connected" | "disconnecting";

export interface StatusInfo {
  status: ConnStatus;
  configId: string | null;
  configName: string | null;
  pingMs: number | null;
  publicIp: string | null;
}

export interface StatsInfo {
  downBps: number;
  upBps: number;
  totalDown: number;
  totalUp: number;
  uptimeMs: number;
}

export interface AppSettings {
  socksPort: number;
  httpPort: number;
  apiPort: number;
  setSystemProxy: boolean;
  autoConnect: boolean;
  minimizeToTray: boolean;
  launchAtStartup: boolean;
  sniffing: boolean;
  bypassLan: boolean;
  tunMode: boolean;
}

export interface CoreInfo {
  installed: boolean;
  path: string | null;
  version: string | null;
  platform: string;
}

export interface CoreProgress {
  stage: "downloading" | "extracting" | "done" | "error";
  received: number;
  total: number;
  message: string | null;
}

export interface UsageEntry {
  down: number;
  up: number;
}

export interface UsageData {
  totalDown: number;
  totalUp: number;
  perConfig: Record<string, UsageEntry>;
}

export interface StateSnapshot {
  status: ConnStatus;
  activeConfigId: string | null;
  uptimeMs: number;
  core: CoreInfo;
  settings: AppSettings;
  appVersion: string;
}

export const DEFAULT_SETTINGS: AppSettings = {
  socksPort: 10808,
  httpPort: 10809,
  apiPort: 15490,
  setSystemProxy: true,
  autoConnect: false,
  minimizeToTray: true,
  launchAtStartup: false,
  sniffing: true,
  bypassLan: true,
  tunMode: false,
};

export const PROTOCOL_LABELS: Record<Protocol, string> = {
  vless: "VLESS",
  trojan: "TROJAN",
  vmess: "VMESS",
  shadowsocks: "SHADOWSOCKS",
  hysteria2: "HY2",
  tuic: "TUIC",
  anytls: "ANYTLS",
  wireguard: "WG",
  ssh: "SSH",
  socks5: "SOCKS5",
  http: "HTTP",
};
