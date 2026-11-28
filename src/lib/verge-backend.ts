import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getVersion as getAppVersion } from "@tauri-apps/api/app";
import { fetch as tauriFetch } from "@tauri-apps/plugin-http";
import { openUrl } from "@tauri-apps/plugin-opener";
import { delayProxyByName, getVersion, MihomoWebSocket } from "tauri-plugin-mihomo-api";
import { load as yamlLoad } from "js-yaml";
import type { Backend, Unlisten } from "./backend";
import type {
  AppSettings,
  CoreInfo,
  CoreProgress,
  Protocol,
  ServerConfig,
  StateSnapshot,
  StatsInfo,
  StatusInfo,
  UsageData,
} from "./types";
import { parseLinks, buildProfileYaml, looksLikeClashYaml } from "./sharelink";

/**
 * PandaNet backend bridge — drives the Clash Verge Rev backend (mihomo engine)
 * through its Tauri command surface. The engine, service, system-proxy and
 * profile pipeline are the upstream's battle-tested implementation; this file
 * is the only translation layer between the PandaNet UI and that backend.
 */

type AnyObj = Record<string, any>;

const LS_TOTALS = "pn_totals";
const LS_AUTOCONNECT = "pn_autoconnect";
const LS_MINTRAY = "pn_mintray";
const LS_SNIFFING = "pn_sniffing";
const LS_TUN = "pn_tun";
const LS_PORTS_INIT = "pn_ports_init";

const LATENCY_URL = "https://cp.cloudflare.com/generate_204";

function lsGet(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function lsSet(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* private mode */
  }
}

async function safeInvoke<T>(cmd: string, args?: AnyObj): Promise<T | null> {
  try {
    return await invoke<T>(cmd, args);
  } catch {
    return null;
  }
}

function unwrap<T>(p: Promise<T>): Promise<T> {
  return p.catch((e) => {
    const msg = typeof e === "string" ? e : (e as AnyObj)?.message ?? (e as AnyObj)?.detail ?? JSON.stringify(e);
    throw new Error(String(msg));
  });
}

function protocolFromType(t: string): Protocol {
  switch (String(t || "").toLowerCase()) {
    case "vless":
      return "vless";
    case "vmess":
      return "vmess";
    case "trojan":
      return "trojan";
    case "ss":
    case "shadowsocks":
      return "shadowsocks";
    case "hysteria2":
      return "hysteria2";
    case "tuic":
      return "tuic";
    case "anytls":
      return "anytls";
    case "wireguard":
      return "wireguard";
    case "ssh":
      return "ssh";
    case "socks5":
      return "socks5";
    case "http":
      return "http";
    default:
      return "vless";
  }
}

export class VergeBackend implements Backend {
  kind = "tauri" as const;

  private statusSubs = new Set<(i: StatusInfo) => void>();
  private statsSubs = new Set<(s: StatsInfo) => void>();
  private coreSubs = new Set<(p: CoreProgress) => void>();

  private latencyCache = new Map<string, number | null>();
  private testingIds = new Set<string>();

  private ws: MihomoWebSocket | null = null;
  private sessionDown = 0;
  private sessionUp = 0;
  private connTime = 0;
  private tickCount = 0;
  private publicIp: string | null = null;
  private ipFetching = false;

  private appVersion = "2.0.0";
  private engineVersion: string | null = null;
  private lastStatus: StatusInfo = {
    status: "disconnected",
    configId: null,
    configName: null,
    pingMs: null,
    publicIp: null,
  };

  constructor() {
    void getAppVersion()
      .then((v) => {
        this.appVersion = v;
        void this.recomputeStatus();
      })
      .catch(() => {});
  }

  // ------------------------------------------------------------------
  // State
  // ------------------------------------------------------------------

  async getState(): Promise<StateSnapshot> {
    const verge = (await safeInvoke<AnyObj>("get_verge_config")) ?? {};
    const profiles = (await safeInvoke<AnyObj>("get_profiles")) ?? {};
    if (this.engineVersion === null) {
      try {
        const v = await getVersion();
        this.engineVersion = v?.version ?? null;
      } catch {
        this.engineVersion = null;
      }
    }
    const core: CoreInfo = {
      installed: !!this.engineVersion,
      path: null,
      version: this.engineVersion,
      platform: "windows",
    };
    return {
      status: this.lastStatus.status,
      activeConfigId: (profiles as AnyObj)?.current ?? null,
      uptimeMs: this.connTime ? Date.now() - this.connTime : 0,
      core,
      settings: this.mapSettings(verge),
      appVersion: this.appVersion,
    };
  }

  private mapSettings(verge: AnyObj): AppSettings {
    return {
      socksPort: verge?.verge_socks_port ?? 10808,
      httpPort: verge?.verge_port ?? 10809,
      apiPort: 15490,
      setSystemProxy: !!verge?.enable_system_proxy,
      autoConnect: lsGet(LS_AUTOCONNECT) === "1",
      minimizeToTray: lsGet(LS_MINTRAY) !== "0",
      launchAtStartup: !!verge?.enable_auto_launch,
      sniffing: lsGet(LS_SNIFFING) !== "0",
      bypassLan: verge?.use_default_bypass !== false,
      tunMode: !!verge?.enable_tun_mode,
    };
  }

  private async ensurePorts(): Promise<void> {
    if (lsGet(LS_PORTS_INIT) === "1") return;
    lsSet(LS_PORTS_INIT, "1");
    await safeInvoke("patch_verge_config", {
      payload: { verge_socks_port: 10808, verge_socks_enabled: true, verge_port: 10809, verge_http_enabled: true },
    });
  }

  // ------------------------------------------------------------------
  // Connect / disconnect
  // ------------------------------------------------------------------

  async connect(): Promise<void> {
    const profiles = await unwrap(invoke<AnyObj>("get_profiles"));
    if (!profiles?.current) {
      throw new Error("Add a config first — Configs → Add config");
    }
    await this.ensurePorts();
    const payload: AnyObj = { enable_system_proxy: true };
    if (lsGet(LS_TUN) === "1") payload.enable_tun_mode = true;
    await unwrap(invoke("patch_verge_config", { payload }));
    this.connTime = Date.now();
    this.sessionDown = 0;
    this.sessionUp = 0;
    this.publicIp = null;
    void this.ensureTraffic();
    void this.fetchPublicIp();
    void this.recomputeStatus();
  }

  async disconnect(): Promise<void> {
    const payload: AnyObj = { enable_system_proxy: false, enable_tun_mode: false };
    await unwrap(invoke("patch_verge_config", { payload }));
    this.connTime = 0;
    this.persistTotals();
    this.closeTraffic();
    void this.recomputeStatus();
  }

  async getPublicIp(): Promise<string | null> {
    if (this.publicIp) return this.publicIp;
    await this.fetchPublicIp();
    return this.publicIp;
  }

  private async fetchPublicIp(): Promise<void> {
    if (this.ipFetching) return;
    this.ipFetching = true;
    try {
      const res = await tauriFetch("https://api.ipify.org?format=json", { connectTimeout: 8000 });
      const j = (await res.json()) as { ip?: string };
      this.publicIp = j.ip ?? null;
    } catch {
      this.publicIp = null;
    } finally {
      this.ipFetching = false;
      void this.recomputeStatus();
    }
  }

  // ------------------------------------------------------------------
  // Profiles (configs)
  // ------------------------------------------------------------------

  async getConfigs(): Promise<ServerConfig[]> {
    const profiles = await safeInvoke<AnyObj>("get_profiles");
    const items: AnyObj[] = (profiles?.items ?? []) as AnyObj[];
    const visible = items.filter((it) => it.type === "remote" || it.type === "local");
    const out: ServerConfig[] = [];
    for (const it of visible) {
      const uid = String(it.uid);
      const meta = await this.profileMeta(uid, String(it.name ?? "Config"));
      out.push({
        id: uid,
        name: String(it.name ?? meta.host ?? "Config"),
        protocol: meta.protocol,
        host: meta.host,
        port: meta.port,
        network: meta.network,
        security: meta.security,
        sni: meta.sni,
        addedAt: Number(it.updated ?? 0) * 1000 || Date.now(),
        latencyMs: this.latencyCache.get(uid) ?? null,
      });
    }
    return out;
  }

  private async profileMeta(
    uid: string,
    fallbackName: string,
  ): Promise<{ protocol: Protocol; host: string; port: number; network: string; security: string; sni: string | null }> {
    const empty = { protocol: "vless" as Protocol, host: fallbackName, port: 0, network: "tcp", security: "none", sni: null };
    const content = await safeInvoke<string>("read_profile_file", { index: uid });
    if (!content) return empty;
    try {
      const doc = yamlLoad(content) as AnyObj | null;
      const proxies: AnyObj[] = (doc?.proxies ?? []) as AnyObj[];
      if (!Array.isArray(proxies) || proxies.length === 0) return empty;
      const p = proxies[0];
      const security = p["reality-opts"] ? "reality" : p.tls || p["tls"] === true ? "tls" : "none";
      return {
        protocol: protocolFromType(String(p.type)),
        host: String(p.server ?? fallbackName),
        port: Number(p.port ?? 0),
        network: String(p.network ?? "tcp"),
        security,
        sni: (p.servername ?? p.sni ?? null) as string | null,
      };
    } catch {
      return empty;
    }
  }

  async addLinks(text: string): Promise<number> {
    const { proxies, failed } = parseLinks(text);
    if (proxies.length === 0) return 0;
    let added = 0;
    // One profile per server keeps PandaNet's config-card semantics.
    for (const p of proxies) {
      const yamlText = buildProfileYaml([p]);
      try {
        await unwrap(
          invoke("create_profile", {
            item: { type: "local", name: String(p.name), desc: `${p.type} · ${p.server}:${p.port}` },
            fileData: yamlText,
          }),
        );
        added += 1;
      } catch (e) {
        if (proxies.length === 1) throw e;
      }
    }
    if (added === 0 && proxies.length > 0) {
      throw new Error(failed > 0 ? `No valid links (checked ${proxies.length + failed})` : "Backend rejected the config");
    }
    void this.recomputeStatus();
    return added;
  }

  async addSubscription(url: string): Promise<number> {
    // Preferred: the backend's native remote-profile import (gives auto-update
    // + traffic/expire info when the subscription serves clash YAML).
    try {
      await unwrap(invoke("import_profile", { url, option: null }));
      void this.recomputeStatus();
      return 1;
    } catch {
      /* fall through: maybe a v2ray-style subscription */
    }
    // Fallback: fetch the body ourselves and convert the share links.
    const res = await tauriFetch(url, { connectTimeout: 20000 });
    const body = await res.text();
    if (!res.ok) throw new Error(`Subscription fetch failed (${res.status})`);
    if (looksLikeClashYaml(body)) {
      await unwrap(
        invoke("create_profile", { item: { type: "local", name: url.split("/").pop() || "Subscription", desc: url }, fileData: body }),
      );
      void this.recomputeStatus();
      return 1;
    }
    const { proxies } = parseLinks(body);
    if (proxies.length === 0) throw new Error("Subscription returned no supported configs");
    const yamlText = buildProfileYaml(proxies);
    await unwrap(
      invoke("create_profile", { item: { type: "local", name: url.split("/").pop() || "Subscription", desc: url }, fileData: yamlText }),
    );
    void this.recomputeStatus();
    return proxies.length;
  }

  async removeConfig(id: string): Promise<void> {
    await unwrap(invoke("delete_profile", { index: id }));
    this.latencyCache.delete(id);
    void this.recomputeStatus();
  }

  async selectConfig(id: string): Promise<void> {
    await unwrap(invoke("patch_profiles_config", { profiles: { current: id } }));
    void this.recomputeStatus();
  }

  async testLatency(id: string): Promise<number> {
    if (this.testingIds.has(id)) return this.latencyCache.get(id) ?? -1;
    this.testingIds.add(id);
    try {
      const profiles = await safeInvoke<AnyObj>("get_profiles");
      const current = profiles?.current;
      if (id === current) {
        // True proxy latency through the engine
        const meta = await this.profileMeta(id, "current");
        const name = await this.primaryNodeName(id);
        let ms = -1;
        if (name) {
          try {
            const r = await delayProxyByName(name, LATENCY_URL, 5000);
            ms = Number(r?.delay) || -1;
          } catch {
            ms = -1;
          }
        }
        if (ms < 0 || ms === undefined || ms === null) {
          ms = await this.directProbe(meta.host, meta.port);
        }
        this.latencyCache.set(id, ms >= 0 ? ms : null);
        return ms;
      }
      // Profile not active: probe the server directly (TCP/TLS reachability)
      const meta = await this.profileMeta(id, "");
      const ms = await this.directProbe(meta.host, meta.port);
      this.latencyCache.set(id, ms >= 0 ? ms : null);
      return ms;
    } finally {
      this.testingIds.delete(id);
      // Give listeners a moment to refresh
      setTimeout(() => void this.recomputeStatus(), 60);
    }
  }

  private async primaryNodeName(uid: string): Promise<string | null> {
    const content = await safeInvoke<string>("read_profile_file", { index: uid });
    if (!content) return null;
    try {
      const doc = yamlLoad(content) as AnyObj | null;
      const proxies: AnyObj[] = (doc?.proxies ?? []) as AnyObj[];
      return proxies.length ? String(proxies[0].name) : null;
    } catch {
      return null;
    }
  }

  private async directProbe(host: string, port: number): Promise<number> {
    if (!host || !port) return -1;
    const started = performance.now();
    try {
      const ctl = new AbortController();
      const timer = setTimeout(() => ctl.abort(), 5000);
      await tauriFetch(`https://${host}:${port}/`, { signal: ctl.signal, connectTimeout: 5000 });
      clearTimeout(timer);
      return Math.round(performance.now() - started);
    } catch {
      // Connection errors still prove TCP/TLS reachability timing when fast
      const elapsed = Math.round(performance.now() - started);
      return elapsed > 0 && elapsed < 5000 ? elapsed : -1;
    }
  }

  // ------------------------------------------------------------------
  // Settings
  // ------------------------------------------------------------------

  async getSettings(): Promise<AppSettings> {
    const verge = (await safeInvoke<AnyObj>("get_verge_config")) ?? {};
    return this.mapSettings(verge);
  }

  async setSettings(patch: Partial<AppSettings>): Promise<AppSettings> {
    const payload: AnyObj = {};
    if (patch.socksPort !== undefined) {
      payload.verge_socks_port = patch.socksPort;
      payload.verge_socks_enabled = true;
    }
    if (patch.httpPort !== undefined) {
      payload.verge_port = patch.httpPort;
      payload.verge_http_enabled = true;
    }
    if (patch.setSystemProxy !== undefined) payload.enable_system_proxy = patch.setSystemProxy;
    if (patch.bypassLan !== undefined) payload.use_default_bypass = patch.bypassLan;
    if (patch.launchAtStartup !== undefined) payload.enable_auto_launch = patch.launchAtStartup;
    if (patch.tunMode !== undefined) {
      payload.enable_tun_mode = patch.tunMode;
      lsSet(LS_TUN, patch.tunMode ? "1" : "0");
    }
    if (Object.keys(payload).length > 0) {
      if (payload.enable_tun_mode === true) await this.ensureService();
      await unwrap(invoke("patch_verge_config", { payload }));
    }
    if (patch.sniffing !== undefined) {
      lsSet(LS_SNIFFING, patch.sniffing ? "1" : "0");
      const sniffer = patch.sniffing
        ? {
            enable: true,
            "override-destination": false,
            "force-dns-mapping": true,
            sniff: {
              HTTP: { ports: [80, "8080-8888"] },
              TLS: { ports: [443, 8443] },
            },
          }
        : { enable: false };
      await safeInvoke("patch_clash_config", { payload: { sniffer } });
    }
    if (patch.autoConnect !== undefined) lsSet(LS_AUTOCONNECT, patch.autoConnect ? "1" : "0");
    if (patch.minimizeToTray !== undefined) lsSet(LS_MINTRAY, patch.minimizeToTray ? "1" : "0");
    void this.recomputeStatus();
    return this.getSettings();
  }

  private async ensureService(): Promise<void> {
    try {
      const st = await invoke<AnyObj>("get_runtime_state");
      if (st?.service === "ready" || st?.serviceUsable) return;
      if (st?.service === "notInstalled" || st?.pendingAction === "install") {
        const r = await invoke<AnyObj>("install_service");
        if (r?.status === "sidecar") throw new Error("Service unavailable — falling back to system-proxy only");
      }
    } catch (e) {
      if ((e as Error)?.message?.includes("sidecar")) throw e;
      // non-fatal
    }
  }

  async setAutostart(enabled: boolean): Promise<void> {
    await unwrap(invoke("patch_verge_config", { payload: { enable_auto_launch: enabled } }));
  }

  // ------------------------------------------------------------------
  // Usage / misc
  // ------------------------------------------------------------------

  private readTotals(): { down: number; up: number } {
    try {
      const raw = lsGet(LS_TOTALS);
      if (raw) {
        const j = JSON.parse(raw);
        return { down: Number(j.down) || 0, up: Number(j.up) || 0 };
      }
    } catch {
      /* ignore */
    }
    return { down: 0, up: 0 };
  }

  private persistTotals(): void {
    const t = this.readTotals();
    lsSet(LS_TOTALS, JSON.stringify({ down: t.down + this.sessionDown, up: t.up + this.sessionUp }));
  }

  async getUsage(): Promise<UsageData> {
    const t = this.readTotals();
    return { totalDown: t.down + this.sessionDown, totalUp: t.up + this.sessionUp, perConfig: {} };
  }

  async coreStatus(): Promise<CoreInfo> {
    try {
      const v = await getVersion();
      this.engineVersion = v?.version ?? null;
    } catch {
      this.engineVersion = null;
    }
    return {
      installed: !!this.engineVersion,
      path: null,
      version: this.engineVersion,
      platform: "windows",
    };
  }

  async coreDownload(): Promise<void> {
    // Engine ships with the app; restart it instead.
    await unwrap(invoke("restart_core"));
  }

  async openLogs(): Promise<void> {
    await unwrap(invoke("open_logs_dir"));
  }

  async openUrl(url: string): Promise<void> {
    await openUrl(url);
  }

  // ------------------------------------------------------------------
  // Live stats (mihomo websocket)
  // ------------------------------------------------------------------

  private async ensureTraffic(): Promise<void> {
    if (this.ws) return;
    try {
      const ws = await MihomoWebSocket.connect_traffic();
      ws.addListener((msg) => {
        try {
          const data = JSON.parse(String((msg as AnyObj)?.data ?? "{}")) as { up?: number; down?: number };
          const down = Number(data?.down) || 0;
          const up = Number(data?.up) || 0;
          this.sessionDown += down;
          this.sessionUp += up;
          this.tickCount += 1;
          if (this.tickCount % 15 === 0) this.persistTotals();
          const snap: StatsInfo = {
            downBps: down,
            upBps: up,
            totalDown: this.sessionDown,
            totalUp: this.sessionUp,
            uptimeMs: this.connTime ? Date.now() - this.connTime : 0,
          };
          this.statsSubs.forEach((cb) => cb(snap));
        } catch {
          /* malformed frame */
        }
      });
      this.ws = ws;
    } catch {
      this.ws = null;
      setTimeout(() => {
        if (this.statusSubs.size > 0 && this.connTime) void this.ensureTraffic();
      }, 5000);
    }
  }

  private closeTraffic(): void {
    const ws = this.ws;
    this.ws = null;
    if (ws) {
      void ws.close().catch(() => {});
    }
  }

  // ------------------------------------------------------------------
  // Event subscriptions
  // ------------------------------------------------------------------

  private async recomputeStatus(): Promise<void> {
    const verge = (await safeInvoke<AnyObj>("get_verge_config")) ?? {};
    const runState = await safeInvoke<AnyObj>("get_runtime_state");
    const profiles = (await safeInvoke<AnyObj>("get_profiles")) ?? {};
    const enabled = !!verge.enable_system_proxy || !!verge.enable_tun_mode;
    const coreUp = runState ? runState.mode !== "NotRunning" : false;
    const items: AnyObj[] = (profiles?.items ?? []) as AnyObj[];
    const currentUid = (profiles?.current as string) ?? null;
    const current = items.find((i) => i.uid === currentUid);
    let status: StatusInfo["status"];
    if (enabled && coreUp) status = "connected";
    else if (enabled) status = "connecting";
    else status = "disconnected";
    const snap: StatusInfo = {
      status,
      configId: currentUid,
      configName: current ? String(current.name ?? "Config") : null,
      pingMs: currentUid ? (this.latencyCache.get(currentUid) ?? null) : null,
      publicIp: status === "connected" ? this.publicIp : null,
    };
    const changed = JSON.stringify(snap) !== JSON.stringify(this.lastStatus);
    this.lastStatus = snap;
    if (changed) this.statusSubs.forEach((cb) => cb(snap));
    else this.statusSubs.forEach((cb) => cb(snap));
  }

  async onStatus(cb: (info: StatusInfo) => void): Promise<Unlisten> {
    this.statusSubs.add(cb);
    const unsubs: UnlistenFn[] = [];
    for (const ev of ["verge://refresh-verge-config", "verge://run-state-changed", "verge://refresh-profiles", "profile-changed"]) {
      try {
        unsubs.push(await listen(ev, () => void this.recomputeStatus()));
      } catch {
        /* event bus unavailable */
      }
    }
    unsubs.push(await listen("verge://refresh-clash-config", () => void this.ensureTraffic()));
    void this.recomputeStatus();
    return () => {
      this.statusSubs.delete(cb);
      unsubs.forEach((u) => {
        try {
          u();
        } catch {
          /* ignore */
        }
      });
    };
  }

  async onStats(cb: (stats: StatsInfo) => void): Promise<Unlisten> {
    this.statsSubs.add(cb);
    void this.ensureTraffic();
    return () => {
      this.statsSubs.delete(cb);
    };
  }

  async onCoreProgress(cb: (p: CoreProgress) => void): Promise<Unlisten> {
    this.coreSubs.add(cb);
    // The engine ships bundled — report ready immediately.
    setTimeout(() => cb({ stage: "done", received: 0, total: 0, message: null }), 60);
    return () => {
      this.coreSubs.delete(cb);
    };
  }
}
