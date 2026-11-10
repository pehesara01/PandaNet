using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json;
using PandaNet.Models;

namespace PandaNet.Services;

/// <summary>
/// Parses and builds Xray-style share links:
/// vless://, vmess://, trojan://, ss:// (SIP002 + legacy).
/// </summary>
public static class ShareLinkParser
{
    public static List<ServerProfile> ParseMany(string? text)
    {
        var result = new List<ServerProfile>();
        if (string.IsNullOrWhiteSpace(text)) return result;
        foreach (var raw in text.Split('\n'))
        {
            var p = Parse(raw);
            if (p != null) result.Add(p);
        }
        return result;
    }

    public static ServerProfile? Parse(string? link)
    {
        if (string.IsNullOrWhiteSpace(link)) return null;
        link = link.Trim();
        try
        {
            if (link.StartsWith("vless://", StringComparison.OrdinalIgnoreCase)) return ParseVless(link);
            if (link.StartsWith("vmess://", StringComparison.OrdinalIgnoreCase)) return ParseVmess(link);
            if (link.StartsWith("trojan://", StringComparison.OrdinalIgnoreCase)) return ParseTrojan(link);
            if (link.StartsWith("ss://", StringComparison.OrdinalIgnoreCase)) return ParseShadowsocks(link);
        }
        catch
        {
            return null;
        }
        return null;
    }

    // ------------------------------------------------------------------ VLESS

    private static ServerProfile ParseVless(string link)
    {
        var uri = new Uri(link);
        var q = QueryOf(uri);
        var p = new ServerProfile
        {
            Protocol = ProxyProtocol.Vless,
            Address = StripBrackets(uri.Host),
            Port = uri.Port > 0 ? uri.Port : 443,
            IdOrPassword = Uri.UnescapeDataString(uri.UserInfo ?? ""),
            Remark = RemarkOf(uri)
        };
        p.Encryption = FirstNonEmpty(Get(q, "encryption"), "none");
        p.Security = FirstNonEmpty(Get(q, "security"), "none").ToLowerInvariant();
        p.Sni = Get(q, "sni") ?? "";
        p.Alpn = Get(q, "alpn") ?? "";
        p.Fingerprint = Get(q, "fp") ?? "";
        p.Flow = Get(q, "flow") ?? "";
        p.RealityPublicKey = Get(q, "pbk") ?? "";
        p.RealityShortId = Get(q, "sid") ?? "";
        p.SpiderX = Get(q, "spx") ?? "";
        p.Network = FirstNonEmpty(Get(q, "type"), "tcp").ToLowerInvariant();
        p.Path = Get(q, "path") ?? "";
        p.Host = Get(q, "host") ?? "";
        p.HeaderType = Get(q, "headerType") ?? "";
        p.GrpcServiceName = Get(q, "serviceName") ?? "";
        p.XhttpMode = Get(q, "mode") ?? "";
        p.AllowInsecure = Get(q, "allowInsecure") == "1" || Get(q, "insecure") == "1";
        if (p.IsReality) p.AllowInsecure = false;
        return p;
    }

    // ------------------------------------------------------------------ VMESS

    private static ServerProfile ParseVmess(string link)
    {
        var json = DecodeBase64(link.Substring("vmess://".Length));
        using var doc = JsonDocument.Parse(json);
        var r = doc.RootElement;

        string S(string name)
        {
            if (!r.TryGetProperty(name, out var el)) return "";
            return el.ValueKind == JsonValueKind.String
                ? el.GetString() ?? ""
                : el.ToString();
        }

        var p = new ServerProfile
        {
            Protocol = ProxyProtocol.Vmess,
            Remark = S("ps"),
            Address = StripBrackets(S("add")),
            Port = int.TryParse(S("port"), out var port) ? port : 443,
            IdOrPassword = S("id"),
            AlterId = int.TryParse(S("aid"), out var aid) ? aid : 0,
            Encryption = string.IsNullOrWhiteSpace(S("scy")) ? "auto" : S("scy"),
            Network = FirstNonEmpty(S("net"), "tcp").ToLowerInvariant(),
            HeaderType = S("type") == "http" ? "http" : "",
            Host = S("host"),
            Path = S("path"),
            Sni = S("sni"),
            Alpn = S("alpn"),
            Fingerprint = S("fp")
        };
        var tls = S("tls").ToLowerInvariant();
        p.Security = tls == "tls" || tls == "reality" ? tls : "none";
        p.RealityPublicKey = S("pbk");
        p.RealityShortId = S("sid");
        p.AllowInsecure = S("allowInsecure") == "1" || S("allowInsecure").Equals("true", StringComparison.OrdinalIgnoreCase);
        return p;
    }

    // ------------------------------------------------------------------ TROJAN

    private static ServerProfile ParseTrojan(string link)
    {
        var uri = new Uri(link);
        var q = QueryOf(uri);
        var p = new ServerProfile
        {
            Protocol = ProxyProtocol.Trojan,
            Address = StripBrackets(uri.Host),
            Port = uri.Port > 0 ? uri.Port : 443,
            IdOrPassword = Uri.UnescapeDataString(uri.UserInfo ?? ""),
            Remark = RemarkOf(uri)
        };
        p.Security = FirstNonEmpty(Get(q, "security"), "tls").ToLowerInvariant();
        p.Sni = Get(q, "sni") ?? "";
        p.Alpn = Get(q, "alpn") ?? "";
        p.Fingerprint = Get(q, "fp") ?? "";
        p.Network = FirstNonEmpty(Get(q, "type"), "tcp").ToLowerInvariant();
        p.Path = Get(q, "path") ?? "";
        p.Host = Get(q, "host") ?? "";
        p.GrpcServiceName = Get(q, "serviceName") ?? "";
        p.HeaderType = Get(q, "headerType") ?? "";
        p.XhttpMode = Get(q, "mode") ?? "";
        p.AllowInsecure = Get(q, "allowInsecure") == "1" || Get(q, "insecure") == "1";
        return p;
    }

    // ------------------------------------------------------------------ SHADOWSOCKS

    private static ServerProfile ParseShadowsocks(string link)
    {
        var rest = link.Substring("ss://".Length);
        var fragIdx = rest.IndexOf('#');
        var remark = "";
        if (fragIdx >= 0)
        {
            remark = Uri.UnescapeDataString(rest.Substring(fragIdx + 1));
            rest = rest.Substring(0, fragIdx);
        }
        // strip query (we do not support SIP003 plugins)
        var qIdx = rest.IndexOf('?');
        string? query = null;
        if (qIdx >= 0)
        {
            query = rest.Substring(qIdx + 1);
            rest = rest.Substring(0, qIdx);
        }
        if (query != null && query.Contains("plugin=", StringComparison.OrdinalIgnoreCase))
            throw new NotSupportedException("Shadowsocks plugins (obfs) are not supported in this version.");

        string method, password, hostPart;
        int atIdx = rest.LastIndexOf('@');
        if (atIdx >= 0)
        {
            // SIP002: [b64(method:password) | plain]@host:port
            var userInfo = rest.Substring(0, atIdx);
            hostPart = rest.Substring(atIdx + 1);
            if (userInfo.Contains(':'))
            {
                var colon = userInfo.IndexOf(':');
                method = userInfo.Substring(0, colon);
                password = Uri.UnescapeDataString(userInfo.Substring(colon + 1));
            }
            else
            {
                var decoded = DecodeBase64(userInfo);
                var colon = decoded.IndexOf(':');
                if (colon < 0) throw new FormatException("Invalid ss userinfo");
                method = decoded.Substring(0, colon);
                password = decoded.Substring(colon + 1);
            }
        }
        else
        {
            // Legacy: ss://b64(method:password@host:port)
            var decoded = DecodeBase64(rest);
            atIdx = decoded.LastIndexOf('@');
            if (atIdx < 0) throw new FormatException("Invalid legacy ss link");
            var cred = decoded.Substring(0, atIdx);
            hostPart = decoded.Substring(atIdx + 1);
            var colon = cred.IndexOf(':');
            if (colon < 0) throw new FormatException("Invalid legacy ss credentials");
            method = cred.Substring(0, colon);
            password = cred.Substring(colon + 1);
        }

        var (host, port) = SplitHostPort(hostPart);
        return new ServerProfile
        {
            Protocol = ProxyProtocol.Shadowsocks,
            Address = host,
            Port = port,
            IdOrPassword = password,
            Encryption = method,
            Network = "tcp",
            Security = "none",
            Remark = string.IsNullOrWhiteSpace(remark) ? host : remark
        };
    }

    // ------------------------------------------------------------------ BUILD (export)

    public static string Build(ServerProfile p)
    {
        return p.Protocol switch
        {
            ProxyProtocol.Vless => BuildVlessLike("vless", p.IdOrPassword, p),
            ProxyProtocol.Trojan => BuildVlessLike("trojan", p.IdOrPassword, p),
            ProxyProtocol.Vmess => BuildVmess(p),
            ProxyProtocol.Shadowsocks => BuildSs(p),
            _ => ""
        };
    }

    private static string BuildVlessLike(string scheme, string user, ServerProfile p)
    {
        var items = new List<string>();
        void Add(string k, string? v)
        {
            if (!string.IsNullOrEmpty(v)) items.Add(Uri.EscapeDataString(k) + "=" + Uri.EscapeDataString(v));
        }
        if (p.Protocol == ProxyProtocol.Vless) Add("encryption", string.IsNullOrEmpty(p.Encryption) ? "none" : p.Encryption);
        if (p.Security is not (null or "" or "none")) Add("security", p.Security);
        Add("sni", p.Sni);
        Add("alpn", p.Alpn);
        Add("fp", p.Fingerprint);
        if (p.IsReality)
        {
            Add("pbk", p.RealityPublicKey);
            Add("sid", p.RealityShortId);
            Add("spx", p.SpiderX);
        }
        Add("flow", p.Flow);
        Add("type", string.IsNullOrEmpty(p.Network) ? "tcp" : p.Network);
        Add("path", p.Path);
        Add("host", p.Host);
        Add("headerType", p.HeaderType);
        Add("serviceName", p.GrpcServiceName);
        Add("mode", p.XhttpMode);
        if (p.AllowInsecure) Add("allowInsecure", "1");
        var query = items.Count > 0 ? "?" + string.Join("&", items) : "";
        var remark = string.IsNullOrEmpty(p.Remark) ? p.Address : p.Remark;
        return $"{scheme}://{Uri.EscapeDataString(user)}@{WrapHost(p.Address)}:{p.Port}{query}#{Uri.EscapeDataString(remark)}";
    }

    private static string BuildVmess(ServerProfile p)
    {
        var payload = JsonSerializer.Serialize(new Dictionary<string, string>
        {
            ["v"] = "2",
            ["ps"] = p.Remark,
            ["add"] = p.Address,
            ["port"] = p.Port.ToString(),
            ["id"] = p.IdOrPassword,
            ["aid"] = p.AlterId.ToString(),
            ["scy"] = string.IsNullOrEmpty(p.Encryption) ? "auto" : p.Encryption,
            ["net"] = string.IsNullOrEmpty(p.Network) ? "tcp" : p.Network,
            ["type"] = p.HeaderType == "http" ? "http" : "none",
            ["host"] = p.Host,
            ["path"] = p.Path,
            ["tls"] = p.Security == "tls" || p.Security == "reality" ? p.Security : "",
            ["sni"] = p.Sni,
            ["fp"] = p.Fingerprint,
            ["alpn"] = p.Alpn
        }, AppJsonContext.Default.DictionaryStringString);
        return "vmess://" + EncodeBase64Url(payload);
    }

    private static string BuildSs(ServerProfile p)
    {
        var userinfo = EncodeBase64Url(p.Encryption + ":" + p.IdOrPassword);
        var remark = string.IsNullOrEmpty(p.Remark) ? p.Address : p.Remark;
        return $"ss://{userinfo}@{WrapHost(p.Address)}:{p.Port}#{Uri.EscapeDataString(remark)}";
    }

    // ------------------------------------------------------------------ Helpers

    public static string DecodeBase64(string s)
    {
        s = s.Trim().Replace("\n", "").Replace("\r", "").Replace(" ", "")
              .Replace('-', '+').Replace('_', '/');
        switch (s.Length % 4)
        {
            case 2: s += "=="; break;
            case 3: s += "="; break;
            case 1: throw new FormatException("Invalid base64 length");
        }
        return Encoding.UTF8.GetString(Convert.FromBase64String(s));
    }

    public static string EncodeBase64Url(string s) =>
        Convert.ToBase64String(Encoding.UTF8.GetBytes(s)).TrimEnd('=').Replace('+', '-').Replace('/', '_');

    internal static (string host, int port) SplitHostPort(string s)
    {
        s = s.Trim().TrimEnd('/');
        int lastColon = s.LastIndexOf(':');
        if (lastColon >= 0 && int.TryParse(s.Substring(lastColon + 1), out var port))
        {
            return (StripBrackets(s.Substring(0, lastColon)), port);
        }
        return (StripBrackets(s), 443);
    }

    internal static string StripBrackets(string host) =>
        string.IsNullOrEmpty(host) ? host : host.Trim().Trim('[', ']');

    private static string RemarkOf(Uri uri)
    {
        var frag = uri.Fragment;
        if (string.IsNullOrEmpty(frag)) return "";
        return Uri.UnescapeDataString(frag.Substring(1)).Trim();
    }

    private static Dictionary<string, string> QueryOf(Uri uri)
    {
        var dict = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        var q = uri.Query;
        if (q.StartsWith('?')) q = q.Substring(1);
        foreach (var part in q.Split('&'))
        {
            if (part.Length == 0) continue;
            var eq = part.IndexOf('=');
            var k = eq >= 0 ? part.Substring(0, eq) : part;
            var v = eq >= 0 ? part.Substring(eq + 1) : "";
            try
            {
                dict[Uri.UnescapeDataString(k)] = Uri.UnescapeDataString(v);
            }
            catch
            {
                dict[k] = v;
            }
        }
        return dict;
    }

    private static string? Get(Dictionary<string, string> q, string key) =>
        q.TryGetValue(key, out var v) ? v : null;

    internal static string FirstNonEmpty(params string?[] values) =>
        values.FirstOrDefault(v => !string.IsNullOrWhiteSpace(v)) ?? "";

    public static string WrapHost(string host) =>
        host.Contains(':') ? "[" + host + "]" : host;
}
