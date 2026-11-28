import { dump as yamlDump, load as yamlLoad } from "js-yaml";

/**
 * Share-link parsing (vless / vmess / trojan / ss) -> mihomo (Clash.Meta) proxy entries.
 *
 * PandaNet grafts the proven Clash Verge Rev backend (mihomo engine). This module
 * converts the share links the PandaNet UI collects into a mihomo profile YAML,
 * which the backend then validates through the real core before applying.
 */

export interface LinkParseResult {
  proxies: Record<string, unknown>[];
  failed: number;
}

function safeDecodeURIComponent(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

function tryBase64(s: string): string | null {
  const trimmed = s.trim().replace(/-/g, "+").replace(/_/g, "/");
  if (!/^[A-Za-z0-9+/=\s]+$/.test(trimmed) || trimmed.length < 8) return null;
  try {
    const bin = atob(trimmed.replace(/\s+/g, ""));
    // Must be printable to be a useful payload
    if (/[\x00-\x08\x0e-\x1f]/.test(bin)) return null;
    return bin;
  } catch {
    return null;
  }
}

function uniqueName(name: string, taken: Set<string>): string {
  let candidate = name || "Server";
  let i = 2;
  while (taken.has(candidate)) {
    candidate = `${name} (${i})`;
    i += 1;
  }
  taken.add(candidate);
  return candidate;
}

/** Parse query params of a share link into a plain map (url-decoded). */
function queryParams(u: URLSearchParams): Record<string, string> {
  const out: Record<string, string> = {};
  u.forEach((v, k) => {
    out[k.toLowerCase()] = safeDecodeURIComponent(v);
  });
  return out;
}

function transportOpts(q: Record<string, string>, network: string, fallbackHost: string): Record<string, unknown> {
  const opts: Record<string, unknown> = {};
  if (network === "ws") {
    const ws: Record<string, unknown> = { path: q.path || "/" };
    const headers: Record<string, string> = {};
    if (q.host) headers.Host = q.host;
    else if (fallbackHost && q["headerhost"]) headers.Host = q["headerhost"];
    if (Object.keys(headers).length) ws.headers = headers;
    opts["ws-opts"] = ws;
  } else if (network === "grpc") {
    opts["grpc-opts"] = { "grpc-service-name": q.servicename || q.path || "" };
  } else if (network === "h2" || network === "http") {
    opts["http-opts"] = {
      method: "GET",
      path: [q.path || "/"],
      headers: q.host ? { Host: [q.host] } : {},
    };
  }
  return opts;
}

function parseVless(urlStr: string, taken: Set<string>): Record<string, unknown> | null {
  // vless://uuid@host:port?...#name
  const m = urlStr.match(/^vless:\/\/([^@/?#]+)@([^:/?#]+):(\d+)(?:\?([^#]*))?(?:#(.*))?$/i);
  if (!m) return null;
  const [, uuid, host, portStr, query, frag] = m;
  const q = queryParams(new URLSearchParams(query || ""));
  const name = uniqueName(safeDecodeURIComponent(frag || "").trim() || `${host}`, taken);

  const security = (q.security || q.encryption || "").toLowerCase();
  const isReality = security === "reality";
  const isTls = isReality || security === "tls";
  const rawNet = (q.type || "tcp").toLowerCase();
  const network = rawNet === "http" || rawNet === "httpupgrade" ? (rawNet === "http" ? "http" : "ws") : rawNet;

  const proxy: Record<string, unknown> = {
    name,
    type: "vless",
    server: host,
    port: parseInt(portStr, 10),
    uuid,
    udp: true,
  };

  if (q.flow) proxy.flow = q.flow;
  if (isTls) {
    proxy.tls = true;
    if (q.sni) proxy.servername = q.sni;
    if (isReality) {
      const ro: Record<string, unknown> = {};
      if (q.pbk) ro["public-key"] = q.pbk;
      if (q.sid) ro["short-id"] = q.sid;
      proxy["reality-opts"] = ro;
      proxy["client-fingerprint"] = q.fp || "chrome";
    } else if (q.fp) {
      proxy["client-fingerprint"] = q.fp;
    }
    if (q.alpn) proxy.alpn = q.alpn.split(",").map((a) => a.trim()).filter(Boolean);
    if (q.allowinsecure === "1" || q.insecure === "1") proxy["skip-cert-verify"] = true;
  }
  if (network && network !== "tcp") {
    proxy.network = network;
    Object.assign(proxy, transportOpts(q, network, host));
  }
  if (network === "ws" && q.path) {
    // handled in transportOpts
  }
  return proxy;
}

function parseTrojan(urlStr: string, taken: Set<string>): Record<string, unknown> | null {
  const m = urlStr.match(/^trojan:\/\/([^@/?#]+)@([^:/?#]+):(\d+)(?:\?([^#]*))?(?:#(.*))?$/i);
  if (!m) return null;
  const [, password, host, portStr, query, frag] = m;
  const q = queryParams(new URLSearchParams(query || ""));
  const name = uniqueName(safeDecodeURIComponent(frag || "").trim() || `${host}`, taken);

  const rawNet = (q.type || "tcp").toLowerCase();
  const network = rawNet === "http" ? "http" : rawNet;

  const proxy: Record<string, unknown> = {
    name,
    type: "trojan",
    server: host,
    port: parseInt(portStr, 10),
    password: safeDecodeURIComponent(password),
    udp: true,
  };

  if (q.sni) proxy.sni = q.sni;
  if (q.alpn) proxy.alpn = q.alpn.split(",").map((a) => a.trim()).filter(Boolean);
  if (q.allowinsecure === "1" || q.insecure === "1") proxy["skip-cert-verify"] = true;
  if (q.fp) proxy["client-fingerprint"] = q.fp;
  if (network && network !== "tcp") {
    proxy.network = network;
    Object.assign(proxy, transportOpts(q, network, host));
  }
  return proxy;
}

function parseVmess(urlStr: string, taken: Set<string>): Record<string, unknown> | null {
  const body = urlStr.slice("vmess://".length);
  let json: Record<string, unknown> | null = null;
  const decoded = tryBase64(body);
  if (decoded) {
    try {
      json = JSON.parse(decoded);
    } catch {
      json = null;
    }
  }
  if (!json) return null;

  const host = String(json.add || "");
  const port = parseInt(String(json.port || "0"), 10);
  if (!host || !port) return null;
  const name = uniqueName(String(json.ps || "").trim() || host, taken);
  const rawNet = String(json.net || "tcp").toLowerCase();
  const network = rawNet === "httpupgrade" ? "ws" : rawNet;

  const q: Record<string, string> = {
    path: String(json.path || ""),
    host: String(json.host || ""),
    servicename: String(json.path || ""),
    sni: String(json.sni || String(json.host || "")),
    alpn: String(json.alpn || ""),
    fp: String(json.fp || ""),
  };

  const proxy: Record<string, unknown> = {
    name,
    type: "vmess",
    server: host,
    port,
    uuid: String(json.id || ""),
    alterId: parseInt(String(json.aid ?? json.alterId ?? "0"), 10) || 0,
    cipher: String(json.scy || "auto"),
    udp: true,
  };

  if (String(json.tls || "") === "tls") {
    proxy.tls = true;
    if (q.sni) proxy.servername = q.sni;
    if (q.alpn) proxy.alpn = q.alpn.split(",").map((a) => a.trim()).filter(Boolean);
    if (q.fp) proxy["client-fingerprint"] = q.fp;
  }
  if (network && network !== "tcp") {
    proxy.network = network;
    Object.assign(proxy, transportOpts(q, network, host));
  }
  return proxy;
}

function parseSs(urlStr: string, taken: Set<string>): Record<string, unknown> | null {
  // Formats:
  //  ss://base64(method:password)@host:port#name
  //  ss://base64(method:password@host:port)#name
  //  ss://method:password@host:port#name  (legacy plain)
  const body = urlStr.slice("ss://".length);
  let name = "";
  let userinfo = "";
  let host = "";
  let port = "";
  let plugin = "";
  const hashIdx = body.indexOf("#");
  if (hashIdx >= 0) {
    name = safeDecodeURIComponent(body.slice(hashIdx + 1)).trim();
    const noFrag = body.slice(0, hashIdx);
    const at = noFrag.lastIndexOf("@");
    if (at >= 0) {
      userinfo = noFrag.slice(0, at);
      const hp = noFrag.slice(at + 1).split("/")[0].split("?")[0];
      const hi = hp.lastIndexOf(":");
      host = hp.slice(0, hi);
      port = hp.slice(hi + 1);
      const qidx = noFrag.indexOf("?");
      if (qidx >= 0) {
        const q = queryParams(new URLSearchParams(noFrag.slice(qidx + 1)));
        plugin = q.plugin || "";
      }
    } else {
      const decoded = tryBase64(noFrag.split("?")[0]);
      if (!decoded) return null;
      const at = decoded.lastIndexOf("@");
      if (at < 0) return null;
      userinfo = decoded.slice(0, at);
      const hp = decoded.slice(at + 1);
      const hi = hp.lastIndexOf(":");
      host = hp.slice(0, hi);
      port = hp.slice(hi + 1);
    }
  } else {
    return null;
  }

  let method = "";
  let password = "";
  const dec = tryBase64(userinfo);
  if (dec && dec.includes(":")) {
    const i = dec.indexOf(":");
    method = dec.slice(0, i);
    password = dec.slice(i + 1);
  } else if (userinfo.includes(":")) {
    const i = userinfo.indexOf(":");
    method = safeDecodeURIComponent(userinfo.slice(0, i));
    password = safeDecodeURIComponent(userinfo.slice(i + 1));
  } else {
    return null;
  }
  if (!method || !host || !port) return null;

  const proxy: Record<string, unknown> = {
    name: uniqueName(name || host, taken),
    type: "ss",
    server: host,
    port: parseInt(port, 10),
    cipher: method,
    password,
    udp: true,
  };
  if (plugin.startsWith("obfs")) {
    const parts = plugin.split(";");
    const popts: Record<string, string> = {};
    for (const p of parts.slice(1)) {
      const [k, v] = p.split("=");
      if (k && v) popts[k] = v;
    }
    proxy.plugin = "obfs";
    proxy["plugin-opts"] = { mode: popts.obfs || "http", host: popts["obfs-host"] || host };
  } else if (plugin.startsWith("v2ray-plugin")) {
    const parts = plugin.split(";");
    const popts: Record<string, unknown> = { mode: "websocket" };
    for (const p of parts.slice(1)) {
      const [k, v] = p.split("=");
      if (!k) continue;
      if (k === "host") popts.host = v;
      if (k === "path") popts.path = v;
      if (k === "tls") popts.tls = true;
    }
    proxy.plugin = "v2ray-plugin";
    proxy["plugin-opts"] = popts;
  }
  return proxy;
}

export function parseOneLink(link: string, taken: Set<string>): Record<string, unknown> | null {
  const s = link.trim();
  if (!s || s.startsWith("//") || s.startsWith("#")) return null;
  const lower = s.toLowerCase();
  try {
    if (lower.startsWith("vless://")) return parseVless(s, taken);
    if (lower.startsWith("trojan://")) return parseTrojan(s, taken);
    if (lower.startsWith("vmess://")) return parseVmess(s, taken);
    if (lower.startsWith("ss://")) return parseSs(s, taken);
  } catch {
    return null;
  }
  return null;
}

/**
 * Parse a block of share links (one per line). Accepts raw links, a whole
 * base64-encoded subscription body, or base64 lines mixed with plain ones.
 */
export function parseLinks(text: string): LinkParseResult {
  let body = text.trim();
  if (!body) return { proxies: [], failed: 0 };

  // Whole-body base64 (typical v2ray subscriptions)
  const decoded = tryBase64(body);
  if (decoded && /(vless|vmess|trojan|ss):\/\//i.test(decoded)) {
    body = decoded;
  }

  const taken = new Set<string>();
  const proxies: Record<string, unknown>[] = [];
  let failed = 0;
  for (const line of body.split(/\r?\n/)) {
    const l = line.trim();
    if (!l) continue;
    const proxy = parseOneLink(l, taken);
    if (proxy) proxies.push(proxy);
    else if (/^[a-z]+:\/\//i.test(l)) failed += 1;
  }
  return { proxies, failed };
}

/** Full mihomo profile YAML for a set of proxies (group + rule included). */
export function buildProfileYaml(proxies: Record<string, unknown>[]): string {
  const names = proxies.map((p) => String(p.name));
  const group = {
    name: "PandaNet",
    type: "select",
    proxies: [...names, "DIRECT"],
  };
  const config = {
    "mixed-port": 7897,
    "allow-lan": false,
    mode: "rule",
    "log-level": "info",
    "unified-delay": true,
    "tcp-concurrent": true,
    proxies,
    "proxy-groups": [group],
    rules: ["MATCH,PandaNet"],
  };
  return yamlDump(config, { lineWidth: -1, noRefs: true });
}

/** Detect an existing mihomo/clash YAML payload (subscription serving clash format). */
export function looksLikeClashYaml(text: string): boolean {
  const t = text.trim();
  if (/^proxies\s*:/m.test(t) || /^proxy-providers\s*:/m.test(t)) return true;
  try {
    const doc = yamlLoad(t) as Record<string, unknown> | null;
    if (doc && typeof doc === "object") return "proxies" in doc || "proxy-providers" in doc;
  } catch {
    /* not yaml */
  }
  return false;
}

export function protocolOfProxy(proxy: Record<string, unknown>): string {
  return String(proxy.type || "").toLowerCase();
}
