using System;
using System.Linq;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using PandaNet.Models;

namespace PandaNet.Services;

/// <summary>Generates Xray-core client JSON config from a server profile.</summary>
public static class ConfigGenerator
{
    private static readonly JsonSerializerOptions _opts = new()
    {
        WriteIndented = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping
    };

    public static string BuildClientConfig(ServerProfile p, AppSettings s)
    {
        var root = new JsonObject
        {
            ["log"] = new JsonObject { ["loglevel"] = string.IsNullOrWhiteSpace(s.LogLevel) ? "warning" : s.LogLevel },
            ["inbounds"] = new JsonArray(
                new JsonObject
                {
                    ["tag"] = "socks-in",
                    ["listen"] = "127.0.0.1",
                    ["port"] = s.SocksPort,
                    ["protocol"] = "socks",
                    ["settings"] = new JsonObject { ["auth"] = "noauth", ["udp"] = true },
                    ["sniffing"] = new JsonObject
                    {
                        ["enabled"] = true,
                        ["destOverride"] = new JsonArray("http", "tls"),
                        ["routeOnly"] = false
                    }
                },
                new JsonObject
                {
                    ["tag"] = "http-in",
                    ["listen"] = "127.0.0.1",
                    ["port"] = s.HttpPort,
                    ["protocol"] = "http",
                    ["settings"] = new JsonObject()
                }),
            ["outbounds"] = new JsonArray(
                BuildOutbound(p),
                new JsonObject { ["tag"] = "direct", ["protocol"] = "freedom", ["settings"] = new JsonObject() },
                new JsonObject { ["tag"] = "block", ["protocol"] = "blackhole", ["settings"] = new JsonObject() }),
            ["routing"] = new JsonObject
            {
                ["domainStrategy"] = "AsIs",
                ["rules"] = new JsonArray(
                    new JsonObject { ["type"] = "field", ["outboundTag"] = "direct", ["ip"] = new JsonArray("geoip:private") },
                    new JsonObject { ["type"] = "field", ["outboundTag"] = "block", ["protocol"] = new JsonArray("bittorrent") })
            }
        };
        return root.ToJsonString(_opts);
    }

    internal static JsonObject BuildOutbound(ServerProfile p)
    {
        var outbound = new JsonObject
        {
            ["tag"] = "proxy",
            ["protocol"] = p.Protocol switch
            {
                ProxyProtocol.Vless => "vless",
                ProxyProtocol.Vmess => "vmess",
                ProxyProtocol.Trojan => "trojan",
                ProxyProtocol.Shadowsocks => "shadowsocks",
                _ => throw new ArgumentOutOfRangeException(nameof(p))
            }
        };

        switch (p.Protocol)
        {
            case ProxyProtocol.Vless:
                outbound["settings"] = new JsonObject
                {
                    ["vnext"] = new JsonArray(new JsonObject
                    {
                        ["address"] = p.Address,
                        ["port"] = p.Port,
                        ["users"] = new JsonArray(new JsonObject
                        {
                            ["id"] = p.IdOrPassword,
                            ["encryption"] = string.IsNullOrEmpty(p.Encryption) ? "none" : p.Encryption,
                            ["flow"] = NullIfEmpty(p.Flow),
                            ["email"] = "pandanet@pandanet.local",
                            ["level"] = 0
                        })
                    })
                };
                break;

            case ProxyProtocol.Vmess:
                outbound["settings"] = new JsonObject
                {
                    ["vnext"] = new JsonArray(new JsonObject
                    {
                        ["address"] = p.Address,
                        ["port"] = p.Port,
                        ["users"] = new JsonArray(new JsonObject
                        {
                            ["id"] = p.IdOrPassword,
                            ["alterId"] = p.AlterId,
                            ["security"] = string.IsNullOrEmpty(p.Encryption) ? "auto" : p.Encryption,
                            ["email"] = "pandanet@pandanet.local",
                            ["level"] = 0
                        })
                    })
                };
                break;

            case ProxyProtocol.Trojan:
                outbound["settings"] = new JsonObject
                {
                    ["servers"] = new JsonArray(new JsonObject
                    {
                        ["address"] = p.Address,
                        ["port"] = p.Port,
                        ["password"] = p.IdOrPassword,
                        ["level"] = 0
                    })
                };
                break;

            case ProxyProtocol.Shadowsocks:
                outbound["settings"] = new JsonObject
                {
                    ["servers"] = new JsonArray(new JsonObject
                    {
                        ["address"] = p.Address,
                        ["port"] = p.Port,
                        ["method"] = p.Encryption,
                        ["password"] = p.IdOrPassword,
                        ["uot"] = false
                    })
                };
                break;
        }

        var stream = BuildStreamSettings(p);
        if (stream != null) outbound["streamSettings"] = stream;
        return outbound;
    }

    internal static JsonObject? BuildStreamSettings(ServerProfile p)
    {
        if (p.Protocol == ProxyProtocol.Shadowsocks) return null;

        var network = string.IsNullOrWhiteSpace(p.Network) ? "tcp" : p.Network.ToLowerInvariant();
        var security = string.IsNullOrWhiteSpace(p.Security) ? "none" : p.Security.ToLowerInvariant();

        var stream = new JsonObject { ["network"] = network, ["security"] = security };

        if (security == "tls")
        {
            stream["tlsSettings"] = new JsonObject
            {
                ["serverName"] = FirstNonEmpty(p.Sni, p.Host, p.Address),
                ["allowInsecure"] = p.AllowInsecure,
                ["alpn"] = SplitList(p.Alpn),
                ["fingerprint"] = NullIfEmpty(p.Fingerprint)
            };
        }
        else if (security == "reality")
        {
            stream["realitySettings"] = new JsonObject
            {
                ["serverName"] = FirstNonEmpty(p.Sni, p.Host, p.Address),
                ["fingerprint"] = string.IsNullOrWhiteSpace(p.Fingerprint) ? "chrome" : p.Fingerprint,
                ["publicKey"] = p.RealityPublicKey,
                ["shortId"] = p.RealityShortId,
                ["spiderX"] = NullIfEmpty(p.SpiderX),
                ["show"] = false
            };
        }

        switch (network)
        {
            case "ws":
            {
                var ws = new JsonObject { ["path"] = string.IsNullOrWhiteSpace(p.Path) ? "/" : p.Path };
                if (!string.IsNullOrWhiteSpace(p.Host))
                    ws["headers"] = new JsonObject { ["Host"] = p.Host };
                stream["wsSettings"] = ws;
                break;
            }
            case "grpc":
            {
                stream["grpcSettings"] = new JsonObject
                {
                    ["serviceName"] = FirstNonEmpty(p.GrpcServiceName, p.Host),
                    ["multiMode"] = false
                };
                break;
            }
            case "httpupgrade":
            {
                stream["httpupgradeSettings"] = new JsonObject
                {
                    ["path"] = PathOrSlash(p.Path),
                    ["host"] = FirstNonEmpty(p.Host, p.Address)
                };
                break;
            }
            case "xhttp":
            {
                stream["xhttpSettings"] = new JsonObject
                {
                    ["path"] = PathOrSlash(p.Path),
                    ["host"] = FirstNonEmpty(p.Host, p.Address),
                    ["mode"] = string.IsNullOrWhiteSpace(p.XhttpMode) ? "auto" : p.XhttpMode
                };
                break;
            }
            case "tcp":
            {
                if (string.Equals(p.HeaderType, "http", StringComparison.OrdinalIgnoreCase))
                {
                    stream["tcpSettings"] = new JsonObject
                    {
                        ["header"] = new JsonObject
                        {
                            ["type"] = "http",
                            ["request"] = new JsonObject
                            {
                                ["version"] = "1.1",
                                ["method"] = "GET",
                                ["path"] = new JsonArray(PathOrSlash(p.Path)),
                                ["headers"] = new JsonObject
                                {
                                    ["User-Agent"] = new JsonArray("Mozilla/5.0 (Windows NT 10.0; WOW64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36"),
                                    ["Accept-Encoding"] = new JsonArray("gzip, deflate"),
                                    ["Connection"] = new JsonArray("keep-alive"),
                                    ["Host"] = new JsonArray(FirstNonEmpty(p.Host, p.Address))
                                }
                            }
                        }
                    };
                }
                break;
            }
        }

        if (security == "none" && network == "tcp" && stream.Count <= 2)
            return null;
        return stream;
    }

    private static JsonNode? NullIfEmpty(string? s) => string.IsNullOrWhiteSpace(s) ? null : s;

    private static JsonArray? SplitList(string? csv)
    {
        if (string.IsNullOrWhiteSpace(csv)) return null;
        var parts = csv.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        return parts.Length == 0 ? null : new JsonArray(parts.Select(x => (JsonNode)x).ToArray());
    }

    private static string PathOrSlash(string? path) => string.IsNullOrWhiteSpace(path) ? "/" : path;

    private static string FirstNonEmpty(params string?[] values) =>
        values.FirstOrDefault(v => !string.IsNullOrWhiteSpace(v)) ?? "";

    /// <summary>Human readable summary for logs.</summary>
    public static string Describe(ServerProfile p) =>
        $"{p.Protocol} {p.Address}:{p.Port} net={p.Network} security={p.Security}";
}
