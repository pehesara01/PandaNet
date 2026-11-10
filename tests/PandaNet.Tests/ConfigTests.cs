using System;
using System.IO;
using System.Text.Json;
using System.Text.Json.Nodes;
using PandaNet.Models;
using PandaNet.Services;
using Xunit;

namespace PandaNet.Tests;

public class ConfigTests
{
    private static JsonObject Parse(string json) => JsonNode.Parse(json)!.AsObject();

    [Fact]
    public void Vless_Reality_Ws_Config_Is_Correct()
    {
        var p = new ServerProfile
        {
            Protocol = ProxyProtocol.Vless,
            Address = "example.com",
            Port = 443,
            IdOrPassword = "uuid-1",
            Security = "reality",
            Sni = "www.microsoft.com",
            Fingerprint = "chrome",
            RealityPublicKey = "PUBKEY",
            RealityShortId = "abcd",
            Flow = "xtls-rprx-vision",
            Network = "ws",
            Path = "/ws",
            Host = "cdn.example.com"
        };
        var s = new AppSettings();
        var json = ConfigGenerator.BuildClientConfig(p, s);
        var root = Parse(json);

        // inbounds
        var inbounds = root["inbounds"]!.AsArray();
        Assert.Equal(2, inbounds.Count);
        Assert.Equal(s.SocksPort, (int)inbounds[0]!["port"]!);
        Assert.Equal(s.HttpPort, (int)inbounds[1]!["port"]!);

        // outbound
        var ob = root["outbounds"]![0]!.AsObject();
        Assert.Equal("vless", (string)ob["protocol"]!);
        var user = ob["settings"]!["vnext"]![0]!["users"]![0]!.AsObject();
        Assert.Equal("uuid-1", (string)user["id"]!);
        Assert.Equal("none", (string)user["encryption"]!);
        Assert.Equal("xtls-rprx-vision", (string)user["flow"]!);

        var stream = ob["streamSettings"]!.AsObject();
        Assert.Equal("ws", (string)stream["network"]!);
        Assert.Equal("reality", (string)stream["security"]!);
        var reality = stream["realitySettings"]!.AsObject();
        Assert.Equal("PUBKEY", (string)reality["publicKey"]!);
        Assert.Equal("abcd", (string)reality["shortId"]!);
        Assert.Equal("www.microsoft.com", (string)reality["serverName"]!);
        Assert.Equal("chrome", (string)reality["fingerprint"]!);
        var ws = stream["wsSettings"]!.AsObject();
        Assert.Equal("/ws", (string)ws["path"]!);
        Assert.Equal("cdn.example.com", (string)ws["headers"]!["Host"]!);

        // routing
        var rules = root["routing"]!["rules"]!.AsArray();
        Assert.True(rules.Count >= 1);
    }

    [Fact]
    public void Vmess_Config_Uses_Auto_Security()
    {
        var p = new ServerProfile
        {
            Protocol = ProxyProtocol.Vmess,
            Address = "1.2.3.4",
            Port = 10086,
            IdOrPassword = "vm-uuid",
            AlterId = 0,
            Encryption = "auto",
            Network = "tcp",
            Security = "none"
        };
        var root = Parse(ConfigGenerator.BuildClientConfig(p, new AppSettings()));
        var ob = root["outbounds"]![0]!.AsObject();
        Assert.Equal("vmess", (string)ob["protocol"]!);
        var user = ob["settings"]!["vnext"]![0]!["users"]![0]!.AsObject();
        Assert.Equal("auto", (string)user["security"]!);
        Assert.Equal(0, (int)user["alterId"]!);
        Assert.Null(ob["streamSettings"]); // plain tcp → no stream settings
    }

    [Fact]
    public void Trojan_Config_Has_Password_And_Tls()
    {
        var p = new ServerProfile
        {
            Protocol = ProxyProtocol.Trojan,
            Address = "t.example.com",
            Port = 443,
            IdOrPassword = "pass123",
            Security = "tls",
            Sni = "t.example.com",
            Network = "tcp"
        };
        var root = Parse(ConfigGenerator.BuildClientConfig(p, new AppSettings()));
        var ob = root["outbounds"]![0]!.AsObject();
        Assert.Equal("trojan", (string)ob["protocol"]!);
        var server = ob["settings"]!["servers"]![0]!.AsObject();
        Assert.Equal("pass123", (string)server["password"]!);
        Assert.Equal("tls", (string)ob["streamSettings"]!["security"]!);
        Assert.True((bool)ob["streamSettings"]!["tlsSettings"]!["allowInsecure"]! == false);
    }

    [Fact]
    public void Shadowsocks_Config_Has_Method()
    {
        var p = new ServerProfile
        {
            Protocol = ProxyProtocol.Shadowsocks,
            Address = "5.6.7.8",
            Port = 8388,
            IdOrPassword = "pw",
            Encryption = "aes-256-gcm"
        };
        var root = Parse(ConfigGenerator.BuildClientConfig(p, new AppSettings()));
        var ob = root["outbounds"]![0]!.AsObject();
        Assert.Equal("shadowsocks", (string)ob["protocol"]!);
        var server = ob["settings"]!["servers"]![0]!.AsObject();
        Assert.Equal("aes-256-gcm", (string)server["method"]!);
        Assert.Equal("pw", (string)server["password"]!);
        Assert.Null(ob["streamSettings"]);
    }

    [Fact]
    public void Tcp_Http_Obfuscation_Generates_Header()
    {
        var p = new ServerProfile
        {
            Protocol = ProxyProtocol.Vmess,
            Address = "1.2.3.4",
            Port = 80,
            IdOrPassword = "u",
            Network = "tcp",
            HeaderType = "http",
            Host = "baidu.com",
            Path = "/upload",
            Security = "none"
        };
        var root = Parse(ConfigGenerator.BuildClientConfig(p, new AppSettings()));
        var ob = root["outbounds"]![0]!.AsObject();
        var tcp = ob["streamSettings"]!["tcpSettings"]!.AsObject();
        Assert.Equal("http", (string)tcp["header"]!["type"]!);
        Assert.Equal("/upload", (string)tcp["header"]!["request"]!["path"]![0]!);
    }

    /// <summary>
    /// Writes sample configs to PANDANET_SAMPLE_DIR (used by the sandbox smoke test).
    /// </summary>
    [Fact]
    public void Writes_Sample_Configs_When_Requested()
    {
        var dir = Environment.GetEnvironmentVariable("PANDANET_SAMPLE_DIR");
        if (string.IsNullOrEmpty(dir)) return; // normal CI run: no-op

        Directory.CreateDirectory(dir);

        var vless = new ServerProfile
        {
            Protocol = ProxyProtocol.Vless,
            Address = "127.0.0.1",
            Port = 443,
            IdOrPassword = "00000000-0000-0000-0000-000000000000",
            Security = "reality",
            Sni = "www.microsoft.com",
            Fingerprint = "chrome",
            RealityPublicKey = "SbVKOEMjK0sIlbwg4akyBg5mL5KZrwED1kLtvREsIdw",
            RealityShortId = "abcd",
            Flow = "xtls-rprx-vision",
            Network = "tcp"
        };
        File.WriteAllText(Path.Combine(dir, "vless-reality.json"),
            ConfigGenerator.BuildClientConfig(vless, new AppSettings()));

        var ss = new ServerProfile
        {
            Protocol = ProxyProtocol.Shadowsocks,
            Address = "127.0.0.1",
            Port = 8388,
            IdOrPassword = "testpw",
            Encryption = "aes-256-gcm"
        };
        File.WriteAllText(Path.Combine(dir, "shadowsocks.json"),
            ConfigGenerator.BuildClientConfig(ss, new AppSettings()));

        Assert.True(File.Exists(Path.Combine(dir, "vless-reality.json")));
    }
}
