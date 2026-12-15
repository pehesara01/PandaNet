export type Protocol = "vless" | "trojan" | "vmess" | "shadowsocks";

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

export type ConnStatus = "disconnected" | "connecting" | "connected" | "disconnecting" | "reconnecting";

export interface StatusInfo {
  status: ConnStatus;
  configId: string | null;
  configName: string | null;
  pingMs: number | null;
  publicIp: string | null;
  /** v2.0.1: null = not connected, true = URL round trip through the tunnel passed, false = engine up but no URL passed (restricted server) */
  verified: boolean | null;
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
  // v1.2 advanced
  allowLan: boolean;
  routingMode: "rule" | "global";
  blockAds: boolean;
  muxEnabled: boolean;
  muxConcurrency: number;
  tcpFastOpen: boolean;
  allowInsecure: boolean;
  fragmentEnabled: boolean;
  fragmentPackets: string;
  fragmentLength: string;
  fragmentInterval: string;
  protectDns: boolean;
  testUrl: string;
  autoReconnect: boolean;
  notifications: boolean;
  // v1.4 VPN (TUN) mode
  vpnMode: boolean;
  strictRoute: boolean;
  // v2.0.1
  strictVerify: boolean;
  dnsIp: string;
  dnsMode: "doh" | "local";
}

export interface SubscriptionInfo {
  url: string;
  name: string | null;
  lastUpdate: number | null;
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
  elevated: boolean;
  tunInstalled: boolean;
  tunActive: boolean;
  verified: boolean | null;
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
  allowLan: false,
  routingMode: "rule",
  blockAds: false,
  muxEnabled: false,
  muxConcurrency: 8,
  tcpFastOpen: false,
  allowInsecure: false,
  fragmentEnabled: false,
  fragmentPackets: "tlshello",
  fragmentLength: "100-200",
  fragmentInterval: "10-20",
  protectDns: true,
  testUrl: "https://www.gstatic.com/generate_204",
  autoReconnect: true,
  notifications: true,
  vpnMode: false,
  strictRoute: true,
  strictVerify: false,
  dnsIp: "1.1.1.1",
  dnsMode: "doh",
};

/** v2.0.1 Server Testing: one real TCP handshake latency result. */
export interface LatencyResult {
  id: string;
  name: string;
  protocol: string;
  host: string;
  port: number;
  latencyMs: number | null;
  error: string | null;
}

export type VpnPhase = "idle" | "downloading" | "elevating" | "switching";

export const VPN_MODE_NEEDS_ADMIN = "VPN_MODE_NEEDS_ADMIN";
export const TUN_LAYER_NOT_INSTALLED = "TUN_LAYER_NOT_INSTALLED";

export const PROTOCOL_LABELS: Record<Protocol, string> = {
  vless: "VLESS",
  trojan: "TROJAN",
  vmess: "VMESS",
  shadowsocks: "SHADOWSOCKS",
};
