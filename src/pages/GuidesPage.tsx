import { ChevronDown } from "lucide-react";

const STEPS = [
  {
    title: "Add your config",
    text: (
      <>
        Open <b>Configs → Add config</b> and paste the <code>vless://</code> or <code>trojan://</code> link your provider gave you — or
        import a whole subscription URL. PandaNet parses everything for you (TCP, WS, gRPC, TLS, REALITY, XTLS-Vision).
      </>
    ),
  },
  {
    title: "Hit the power button",
    text: (
      <>
        Press the big button on the <b>Connect</b> page. PandaNet starts the official Xray core, sets your system proxy automatically and
        builds a fast encrypted tunnel. Watch live speed, ping and uptime while you browse.
      </>
    ),
  },
  {
    title: "Everything routes through the tunnel",
    text: (
      <>
        While connected, your browsers and apps use the local SOCKS5 proxy on <code>127.0.0.1:10808</code> and HTTP proxy on{" "}
        <code>127.0.0.1:10809</code> (system proxy is set for you). LAN addresses stay direct so printing and file sharing keep working.
      </>
    ),
  },
  {
    title: "Close with confidence",
    text: (
      <>
        Closing the window keeps PandaNet in the system tray so your tunnel stays alive. Use the tray icon or the power button to
        disconnect. All your data stays on your device.
      </>
    ),
  },
];

const FAQ = [
  {
    q: "Which protocols does PandaNet support?",
    a: "Anything the official Xray-core supports on the client side: VLESS (incl. XTLS-Vision and REALITY), Trojan, VMess and Shadowsocks — over TCP, WebSocket and gRPC transports with optional TLS.",
  },
  {
    q: "My config works in NetMod / V2Box but failed here before v1.3",
    a: "Fixed in v1.3 — modern Xray cores removed the old \"allow insecure\" option, so self-signed or SNI-fronted servers (the classic free-net setup) failed strict verification. PandaNet now probes your server on connect: valid certificates stay strictly verified, and self-signed ones are automatically pinned so they connect exactly like NetMod.",
  },
  {
    q: "Ping doesn't work / other apps bypass the tunnel — how do I fix it?",
    a: "Switch to VPN Mode on the Connect page (v1.4). Proxy mode only affects browsers and proxy-aware apps — ping (ICMP) never goes through a proxy in ANY client. VPN Mode creates a real system-wide tunnel (wintun adapter + sing-box), so every app, UDP, and even ping replies go through the tunnel, exactly like NetMod. It needs Administrator (Windows asks once) and a one-time ~85 MB engine download.",
  },
  {
    q: "Why does VPN Mode ask for Administrator?",
    a: "Creating a virtual network adapter and changing the system's routing table requires elevated privileges on Windows — the same reason real VPN clients ask. PandaNet restarts itself with your permission; if you decline, it falls back to Proxy mode automatically and nothing changes.",
  },
  {
    q: "How do I use the whole screen?",
    a: "PandaNet opens maximized. Double-click the title bar (or use the maximize button) to switch between maximized and windowed — fullscreen mode is disabled to keep the app frame consistent.",
  },
  {
    q: "The connection failed. What should I check?",
    a: "First check that your config link is still valid with your provider. Then open Settings → Open logs to see the Xray core log. Common causes: expired UUID/password, server under maintenance, or antivirus blocking the core executable.",
  },
  {
    q: "Does it slow down my internet?",
    a: "All proxies add one hop, but PandaNet servers are tuned for minimal overhead — typically well under 5% on healthy routes. Use the built-in latency test on the Configs page to pick the fastest node.",
  },
  {
    q: "Is my data logged?",
    a: "No. PandaNet only stores your config list, settings and traffic counters locally on this device. Nothing is sent anywhere except to the servers you connect to.",
  },
  {
    q: "How do I get more servers?",
    a: "Visit the Store page and grab a PandaNet plan, then paste the new links (or your subscription URL) into Configs.",
  },
];

export default function GuidesPage() {
  return (
    <div className="page">
      <div className="page-header">
        <div>
          <div className="page-title">Guides</div>
          <div className="page-sub">Get connected in under a minute</div>
        </div>
      </div>

      {STEPS.map((s, i) => (
        <div className="guide-step glass" key={s.title}>
          <div className="guide-num">{i + 1}</div>
          <div>
            <div className="guide-title">{s.title}</div>
            <div className="guide-text">{s.text}</div>
          </div>
        </div>
      ))}

      <div className="section-title">FAQ</div>
      {FAQ.map((f) => (
        <details className="faq glass" key={f.q}>
          <summary>
            {f.q}
            <ChevronDown />
          </summary>
          <div className="faq-body">{f.a}</div>
        </details>
      ))}
    </div>
  );
}
