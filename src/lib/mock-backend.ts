import type {
  LatencyResult, Backend, Unlisten } from "./backend";
import type {
  AppSettings,
  CoreInfo,
  CoreProgress,
  ServerConfig,
  StateSnapshot,
  StatsInfo,
  StatusInfo,
  SubscriptionInfo,
  UsageData,
} from "./types";
import { DEFAULT_SETTINGS } from "./types";

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

function seedConfigs(): ServerConfig[] {
  const base = Date.now() - 86400000 * 3;
  const mk = (
    i: number,
    name: string,
    protocol: ServerConfig["protocol"],
    host: string,
    port: number,
    latencyMs: number | null,
  ): ServerConfig => ({
    id: `seed-${i}`,
    name,
    protocol,
    host,
    port,
    network: "tcp",
    security: "tls",
    sni: host,
    addedAt: base + i * 3600_000,
    latencyMs,
  });
  return [
    mk(1, "PandaNet Main (TCP)", "vless", "vpn.pandanet.site", 443, 24),
    mk(2, "Panda-Main (Zoom)-Me", "vless", "104.64.213.182", 443, 41),
    mk(3, "PandaNet Trojan", "trojan", "vpn.pandanet.site", 8443, 28),
  ];
}

export class MockBackend implements Backend {
  kind = "mock" as const;

  private status: StatusInfo = {
    status: "disconnected",
    configId: "seed-1",
    configName: "PandaNet Main (TCP)",
    pingMs: null,
    publicIp: null,
    verified: null,
  };
  private stats: StatsInfo = {
    downBps: 0,
    upBps: 0,
    totalDown: 0,
    totalUp: 0,
    uptimeMs: 0,
  };
  private configs: ServerConfig[] = seedConfigs();
  private settings: AppSettings = { ...DEFAULT_SETTINGS };
  private elevated = false;
  private tunInstalled = false;
  private tunSubs = new Set<(p: CoreProgress) => void>();
  private subscriptions: SubscriptionInfo[] = [];
  private usage: UsageData = {
    totalDown: 24.7 * 1024 ** 3,
    totalUp: 3.1 * 1024 ** 3,
    perConfig: {
      "seed-1": { down: 19.2 * 1024 ** 3, up: 2.4 * 1024 ** 3 },
      "seed-2": { down: 3.4 * 1024 ** 3, up: 0.5 * 1024 ** 3 },
      "seed-3": { down: 2.1 * 1024 ** 3, up: 0.2 * 1024 ** 3 },
    },
  };
  private connectedAt = 0;
  private timer: ReturnType<typeof setInterval> | null = null;
  private phase = 0;
  private downLevel = 0;
  private upLevel = 0;

  private statusSubs = new Set<(i: StatusInfo) => void>();
  private statsSubs = new Set<(s: StatsInfo) => void>();
  private coreSubs = new Set<(p: CoreProgress) => void>();

  private emitStatus() {
    const snap = { ...this.status };
    this.statusSubs.forEach((cb) => cb(snap));
  }
  private emitStats() {
    const snap = { ...this.stats };
    this.statsSubs.forEach((cb) => cb(snap));
  }

  private tick() {
    this.phase += 1;
    // Random-walk traffic levels with occasional bursts for a lively demo.
    const burst = Math.random() < 0.06 ? 1 : 0;
    const targetDown = (this.status.status === "connected" ? 2.6e6 : 0) * (1 + burst * 2.2) * (0.7 + Math.random() * 0.6);
    const targetUp = (this.status.status === "connected" ? 4.2e5 : 0) * (0.6 + Math.random() * 0.8);
    this.downLevel += (targetDown - this.downLevel) * 0.35;
    this.upLevel += (targetUp - this.upLevel) * 0.35;
    const dt = 1.0;
    this.stats.downBps = Math.max(0, this.downLevel * (this.phase % 7 === 0 ? 0.4 : 1));
    this.stats.upBps = Math.max(0, this.upLevel);
    this.stats.totalDown += this.stats.downBps * dt;
    this.stats.totalUp += this.stats.upBps * dt;
    this.stats.uptimeMs = this.connectedAt ? Date.now() - this.connectedAt : 0;
    const id = this.status.configId;
    if (id) {
      const e = this.usage.perConfig[id] ?? { down: 0, up: 0 };
      e.down += this.stats.downBps * dt;
      e.up += this.stats.upBps * dt;
      this.usage.perConfig[id] = e;
      this.usage.totalDown += this.stats.downBps * dt;
      this.usage.totalUp += this.stats.upBps * dt;
    }
    this.emitStats();
  }

  async getState(): Promise<StateSnapshot> {
    return {
      status: this.status.status,
      activeConfigId: this.status.configId,
      uptimeMs: this.stats.uptimeMs,
      core: await this.coreStatus(),
      settings: { ...this.settings },
      appVersion: "1.4.0",
      elevated: this.elevated,
      tunInstalled: this.tunInstalled,
      tunActive: this.settings.vpnMode && this.status.status === "connected",
      verified: this.status.status === "connected" ? this.status.verified ?? false : null,
    };
  }

  async connect(): Promise<void> {
    if (!this.status.configId) throw new Error("No config selected");
    if (this.status.status !== "disconnected") return;
    this.status.status = "connecting";
    this.status.pingMs = null;
    this.status.publicIp = null;
    this.emitStatus();
    await sleep(1400);
    this.connectedAt = Date.now();
    this.stats = { downBps: 0, upBps: 0, totalDown: 0, totalUp: 0, uptimeMs: 0 };
    this.status.status = "connected";
    // realistic URL-test latency (full round trip through the tunnel)
    this.status.pingMs = 55 + Math.floor(Math.random() * 120);
    this.status.publicIp = `112.135.${Math.floor(Math.random() * 200) + 20}.${Math.floor(Math.random() * 220) + 15}`;
    this.emitStatus();
    if (!this.timer) this.timer = setInterval(() => this.tick(), 1000);
  }

  async disconnect(): Promise<void> {
    if (this.status.status === "disconnected") return;
    this.status.status = "disconnecting";
    this.emitStatus();
    await sleep(650);
    this.status.status = "disconnected";
    this.status.pingMs = null;
    this.status.publicIp = null;
    this.connectedAt = 0;
    this.stats = { downBps: 0, upBps: 0, totalDown: this.stats.totalDown, totalUp: this.stats.totalUp, uptimeMs: 0 };
    this.emitStatus();
  }

  async getConfigs(): Promise<ServerConfig[]> {
    return this.configs.map((c) => ({ ...c }));
  }

  async addLinks(text: string): Promise<number> {
    const lines = text
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => /^(vless|trojan|vmess|ss):\/\//i.test(l));
    let added = 0;
    for (const line of lines) {
      const parsed = mockParseLink(line);
      if (parsed) {
        this.configs.push(parsed);
        added++;
      }
    }
    return added;
  }

  async addSubscription(_url: string): Promise<number> {
    await sleep(900);
    const count = 2 + Math.floor(Math.random() * 2);
    const before = this.configs.length;
    const protos: ServerConfig["protocol"][] = ["vless", "trojan", "vmess"];
    for (let i = 0; i < count; i++) {
      const proto = protos[(before + i) % protos.length];
      const host = `sg-node-${before + i}.pandanet.site`;
      this.configs.push({
        id: `sub-${Date.now()}-${i}`,
        name: `PandaNet SG-0${before + i} (${proto === "vless" ? "VLESS" : proto === "trojan" ? "Trojan" : "VMess"})`,
        protocol: proto,
        host,
        port: 443,
        network: Math.random() > 0.6 ? "ws" : "tcp",
        security: "tls",
        sni: host,
        addedAt: Date.now(),
        latencyMs: null,
      });
    }
    if (!this.subscriptions.find((s) => s.url === _url)) {
      this.subscriptions.push({ url: _url, name: null, lastUpdate: Date.now() });
    }
    return count;
  }

  async getSubscriptions(): Promise<SubscriptionInfo[]> {
    return this.subscriptions.map((s) => ({ ...s }));
  }

  async updateSubscription(url: string): Promise<number> {
    return this.addSubscription(url);
  }

  async removeSubscription(url: string): Promise<void> {
    this.subscriptions = this.subscriptions.filter((s) => s.url !== url);
  }

  async removeConfig(id: string): Promise<void> {
    this.configs = this.configs.filter((c) => c.id !== id);
    if (this.status.configId === id) {
      this.status.configId = this.configs[0]?.id ?? null;
      this.status.configName = this.configs[0]?.name ?? null;
      this.emitStatus();
    }
  }

  async selectConfig(id: string): Promise<void> {
    const c = this.configs.find((x) => x.id === id);
    if (!c) throw new Error("Config not found");
    this.status.configId = c.id;
    this.status.configName = c.name;
    this.emitStatus();
  }

  async testLatency(id: string): Promise<number> {
    await sleep(600 + Math.random() * 900);
    const c = this.configs.find((x) => x.id === id);
    // realistic URL-test latency through the tunnel
    const ms = 55 + Math.floor(Math.random() * 220);
    if (c) c.latencyMs = ms;
    return ms;
  }

  async getPublicIp(): Promise<string | null> {
    return this.status.publicIp;
  }

  async getSettings(): Promise<AppSettings> {
    return { ...this.settings };
  }

  async setSettings(patch: Partial<AppSettings>): Promise<AppSettings> {
    this.settings = { ...this.settings, ...patch };
    return { ...this.settings };
  }

  async getUsage(): Promise<UsageData> {
    return JSON.parse(JSON.stringify(this.usage));
  }

  async coreStatus(): Promise<CoreInfo> {
    return {
      installed: true,
      path: "%LocalAppData%\\Programs\\PandaNet\\binaries\\xray.exe",
      version: "26.11.9",
      platform: "windows-x86_64",
    };
  }

  async coreDownload(): Promise<void> {
    const total = 14_500_000;
    let received = 0;
    this.coreSubs.forEach((cb) => cb({ stage: "downloading", received: 0, total, message: null }));
    while (received < total) {
      await sleep(120);
      received = Math.min(total, received + 900_000 + Math.random() * 1_400_000);
      const snap: CoreProgress = { stage: "downloading", received, total, message: null };
      this.coreSubs.forEach((cb) => cb(snap));
    }
    this.coreSubs.forEach((cb) => cb({ stage: "extracting", received, total, message: null }));
    await sleep(800);
    this.coreSubs.forEach((cb) => cb({ stage: "done", received, total, message: null }));
  }

  async openLogs(): Promise<void> {
    console.log("[mock] openLogs");
  }
  async openUrl(url: string): Promise<void> {
    window.open(url, "_blank");
  }
  async setAutostart(enabled: boolean): Promise<void> {
    this.settings.launchAtStartup = enabled;
  }

  // v1.4 VPN (TUN) layer (mock)
  async tunStatus(): Promise<boolean> {
    return this.tunInstalled;
  }
  async tunDownload(): Promise<void> {
    const total = 86_000_000;
    let received = 0;
    this.tunSubs.forEach((cb) => cb({ stage: "downloading", received: 0, total, message: null }));
    while (received < total) {
      await sleep(100);
      received = Math.min(total, received + 5_500_000 + Math.random() * 6_000_000);
      this.tunSubs.forEach((cb) => cb({ stage: "downloading", received, total, message: null }));
    }
    this.tunInstalled = true;
    this.tunSubs.forEach((cb) => cb({ stage: "done", received, total, message: null }));
  }
  async elevateApp(): Promise<void> {
    // mock: pretend the user approved UAC and we restarted elevated
    this.elevated = true;
  }

  // v2.0.1: real TCP pings are a Tauri-backend feature; the mock returns
  // simulated numbers clearly marked as unavailable outside the app.
  async testLatencyAll(): Promise<LatencyResult[]> {
    return [];
  }
  async exportDiagnostics(): Promise<string> {
    return "";
  }

  async onStatus(cb: (info: StatusInfo) => void): Promise<Unlisten> {
    this.statusSubs.add(cb);
    return () => this.statusSubs.delete(cb);
  }
  async onStats(cb: (stats: StatsInfo) => void): Promise<Unlisten> {
    this.statsSubs.add(cb);
    return () => this.statsSubs.delete(cb);
  }
  async onCoreProgress(cb: (p: CoreProgress) => void): Promise<Unlisten> {
    this.coreSubs.add(cb);
    return () => this.coreSubs.delete(cb);
  }
  async onTunProgress(cb: (p: CoreProgress) => void): Promise<Unlisten> {
    this.tunSubs.add(cb);
    return () => this.tunSubs.delete(cb);
  }
}

function mockParseLink(line: string): ServerConfig | null {
  try {
    const m = line.match(/^(vless|trojan|vmess|ss):\/\/([^#]+)(?:#(.*))?$/i);
    if (!m) return null;
    const proto = m[1].toLowerCase() as ServerConfig["protocol"];
    const name = m[3] ? decodeURIComponent(m[3]) : `${proto} server`;
    let host = "example.com";
    let port = 443;
    const at = m[2].match(/^([^@]+)@(\[[^\]]+\]|[^:]+):(\d+)/);
    if (at) {
      host = at[2].replace(/^\[|\]$/g, "");
      port = parseInt(at[3], 10);
    }
    const security = /security=reality/.test(line) ? "reality" : /security=tls/.test(line) || proto !== "vless" ? "tls" : "none";
    const network = /type=ws/.test(line) ? "ws" : /type=grpc/.test(line) ? "grpc" : "tcp";
    return {
      id: `link-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
      name,
      protocol: proto,
      host,
      port,
      network,
      security,
      sni: host,
      addedAt: Date.now(),
      latencyMs: null,
    };
  } catch {
    return null;
  }
}
