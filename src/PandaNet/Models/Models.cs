using System;
using System.Collections.Generic;
using System.Text.Json.Serialization;

namespace PandaNet.Models;

public enum ProxyProtocol
{
    Vless,
    Vmess,
    Trojan,
    Shadowsocks
}

public class ServerProfile
{
    public string Id { get; set; } = Guid.NewGuid().ToString("N");
    public string Remark { get; set; } = "";
    public ProxyProtocol Protocol { get; set; }

    public string Address { get; set; } = "";
    public int Port { get; set; }

    /// <summary>UUID (vless/vmess), password (trojan) or Shadowsocks password.</summary>
    public string IdOrPassword { get; set; } = "";

    /// <summary>vless encryption (none) / vmess security (auto) / ss method (aes-256-gcm...).</summary>
    public string Encryption { get; set; } = "none";
    public int AlterId { get; set; }

    // Transport
    public string Network { get; set; } = "tcp";   // tcp, ws, grpc, httpupgrade, xhttp, kcp
    public string Path { get; set; } = "";
    public string Host { get; set; } = "";          // ws/httpupgrade host header
    public string HeaderType { get; set; } = "";    // tcp http obfs
    public string GrpcServiceName { get; set; } = "";
    public string XhttpMode { get; set; } = "";

    // Security
    public string Security { get; set; } = "none";  // none, tls, reality
    public string Sni { get; set; } = "";
    public string Alpn { get; set; } = "";
    public string Fingerprint { get; set; } = "";
    public string RealityPublicKey { get; set; } = "";
    public string RealityShortId { get; set; } = "";
    public string SpiderX { get; set; } = "";
    public string Flow { get; set; } = "";          // xtls-rprx-vision
    public bool AllowInsecure { get; set; }

    // Meta
    public string SourceTag { get; set; } = "manual";   // manual | sub:<subscription id>
    public DateTime AddedAt { get; set; } = DateTime.Now;

    [JsonIgnore]
    public bool IsReality => string.Equals(Security, "reality", StringComparison.OrdinalIgnoreCase);

    [JsonIgnore]
    public bool IsTlsOrReality => IsReality || string.Equals(Security, "tls", StringComparison.OrdinalIgnoreCase);
}

public class SubscriptionInfo
{
    public string Id { get; set; } = Guid.NewGuid().ToString("N");
    public string Name { get; set; } = "";
    public string Url { get; set; } = "";
    public bool AutoUpdate { get; set; } = true;
    public DateTime? LastUpdated { get; set; }
    public int LastCount { get; set; }
}

public class AppSettings
{
    public int SocksPort { get; set; } = 10808;
    public int HttpPort { get; set; } = 10809;
    public bool SetSystemProxyOnConnect { get; set; } = true;
    public bool HideToTrayOnClose { get; set; } = true;
    public bool StartMinimized { get; set; } = false;
    public bool AutoCheckCoreUpdate { get; set; } = true;
    public string LogLevel { get; set; } = "warning";
    public List<SubscriptionInfo> Subscriptions { get; set; } = new();
    public string? LastSelectedProfileId { get; set; }
}

public class AppConfig
{
    public List<ServerProfile> Profiles { get; set; } = new();
    public AppSettings Settings { get; set; } = new();
}
