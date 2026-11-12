import { Rocket, Infinity as InfinityIcon, Headphones, Globe, ExternalLink, Sparkles } from "lucide-react";
import { useApp } from "../state/AppContext";

const SITE = "https://pandanet.site";

const FEATURES = [
  {
    icon: Rocket,
    title: "Blazing fast nodes",
    desc: "Premium hand-picked servers with direct peering — optimised for Sri Lanka and beyond.",
  },
  {
    icon: InfinityIcon,
    title: "Unlimited bandwidth",
    desc: "No throttling, no data caps, no fair-usage tricks. Stream and game all you want.",
  },
  {
    icon: Headphones,
    title: "24/7 human support",
    desc: "Real people on WhatsApp and Telegram, whenever you need a hand with setup.",
  },
];

export default function StorePage() {
  const { openUrl } = useApp();

  return (
    <div className="page">
      <div className="page-header">
        <div>
          <div className="page-title">Store</div>
          <div className="page-sub">Upgrade your PandaNet experience</div>
        </div>
      </div>

      <div className="cta-card glass" style={{ marginBottom: 18 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10, color: "var(--accent-light)", fontWeight: 700, fontSize: 12.5, letterSpacing: 1.2 }}>
          <Sparkles size={16} /> PANDANET PRO
        </div>
        <div className="cta-title">More speed. More locations. Same panda.</div>
        <div className="cta-sub">
          Unlock all premium nodes, priority routing during peak hours and dedicated streaming IPs. Grab a plan from the official
          PandaNet store and your activation key works instantly in this app.
        </div>
        <button className="btn btn-primary" onClick={() => void openUrl(SITE)}>
          <Globe /> Visit pandanet.site <ExternalLink size={14} />
        </button>
      </div>

      <div className="store-grid">
        {FEATURES.map((f) => (
          <div className="store-card glass" key={f.title}>
            <div className="store-icon">
              <f.icon />
            </div>
            <div className="store-title">{f.title}</div>
            <div className="store-desc">{f.desc}</div>
          </div>
        ))}
      </div>
    </div>
  );
}
