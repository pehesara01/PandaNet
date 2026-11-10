using System;
using System.Text;
using PandaNet.Models;
using PandaNet.Services;
using Xunit;

namespace PandaNet.Tests;

public class ParserTests
{
    [Fact]
    public void Parses_Vless_Reality_With_WebSocket()
    {
        var link = "vless://11111111-2222-3333-4444-555555555555@example.com:443" +
                   "?encryption=none&security=reality&sni=www.microsoft.com&fp=chrome" +
                   "&pbk=SbVKOEMjK0sIlbwg4akyBg5mL5KZrwED1kLtvREsIdw&sid=abcd1234&spx=%2F" +
                   "&type=ws&host=cdn.example.com&path=%2Fws&flow=xtls-rprx-vision" +
                   "#My%20Reality%20Node";
        var p = ShareLinkParser.Parse(link);
        Assert.NotNull(p);
        Assert.Equal(ProxyProtocol.Vless, p!.Protocol);
        Assert.Equal("example.com", p.Address);
        Assert.Equal(443, p.Port);
        Assert.Equal("11111111-2222-3333-4444-555555555555", p.IdOrPassword);
        Assert.Equal("reality", p.Security);
        Assert.Equal("www.microsoft.com", p.Sni);
        Assert.Equal("chrome", p.Fingerprint);
        Assert.Equal("SbVKOEMjK0sIlbwg4akyBg5mL5KZrwED1kLtvREsIdw", p.RealityPublicKey);
        Assert.Equal("abcd1234", p.RealityShortId);
        Assert.Equal("ws", p.Network);
        Assert.Equal("/ws", p.Path);
        Assert.Equal("cdn.example.com", p.Host);
        Assert.Equal("xtls-rprx-vision", p.Flow);
        Assert.Equal("My Reality Node", p.Remark);
        Assert.False(p.AllowInsecure);
    }

    [Fact]
    public void Parses_Vless_Tls_Grpc()
    {
        var link = "vless://uuid-1234@1.2.3.4:8443?encryption=none&security=tls" +
                   "&sni=svc.example.com&type=grpc&serviceName=grpcsvc&fp=firefox#vless-grpc";
        var p = ShareLinkParser.Parse(link)!;
        Assert.Equal("grpc", p.Network);
        Assert.Equal("grpcsvc", p.GrpcServiceName);
        Assert.Equal("tls", p.Security);
        Assert.Equal("firefox", p.Fingerprint);
    }

    [Fact]
    public void Parses_Vmess_Base64Json()
    {
        var json = "{\"v\":\"2\",\"ps\":\"VMess Node\",\"add\":\"5.6.7.8\",\"port\":\"8443\"," +
                   "\"id\":\"aaaa-bbbb\",\"aid\":\"0\",\"net\":\"ws\",\"host\":\"vh.example.com\"," +
                   "\"path\":\"/vpath\",\"tls\":\"tls\",\"sni\":\"vs.example.com\",\"fp\":\"chrome\",\"scy\":\"auto\"}";
        var link = "vmess://" + Convert.ToBase64String(Encoding.UTF8.GetBytes(json));
        var p = ShareLinkParser.Parse(link);
        Assert.NotNull(p);
        Assert.Equal(ProxyProtocol.Vmess, p!.Protocol);
        Assert.Equal("5.6.7.8", p.Address);
        Assert.Equal(8443, p.Port);
        Assert.Equal("aaaa-bbbb", p.IdOrPassword);
        Assert.Equal("ws", p.Network);
        Assert.Equal("/vpath", p.Path);
        Assert.Equal("vh.example.com", p.Host);
        Assert.Equal("tls", p.Security);
        Assert.Equal("auto", p.Encryption);
        Assert.Equal("VMess Node", p.Remark);
    }

    [Fact]
    public void Parses_Trojan_With_PercentEncodedPassword()
    {
        var link = "trojan://my%40pass%23word@t.example.com:443?security=tls" +
                   "&sni=real.example.com&type=tcp#Trojan%20Server";
        var p = ShareLinkParser.Parse(link)!;
        Assert.Equal(ProxyProtocol.Trojan, p.Protocol);
        Assert.Equal("my@pass#word", p.IdOrPassword);
        Assert.Equal("t.example.com", p.Address);
        Assert.Equal(443, p.Port);
        Assert.Equal("tls", p.Security);
        Assert.Equal("real.example.com", p.Sni);
        Assert.Equal("Trojan Server", p.Remark);
    }

    [Fact]
    public void Parses_Shadowsocks_Sip002()
    {
        // base64("aes-256-gcm:secretpw")
        var b64 = Convert.ToBase64String(Encoding.UTF8.GetBytes("aes-256-gcm:secretpw"));
        var link = $"ss://{b64}@1.2.3.4:8388#SS%20Test";
        var p = ShareLinkParser.Parse(link)!;
        Assert.Equal(ProxyProtocol.Shadowsocks, p.Protocol);
        Assert.Equal("aes-256-gcm", p.Encryption);
        Assert.Equal("secretpw", p.IdOrPassword);
        Assert.Equal("1.2.3.4", p.Address);
        Assert.Equal(8388, p.Port);
        Assert.Equal("SS Test", p.Remark);
    }

    [Fact]
    public void Parses_Shadowsocks_Plain_Userinfo()
    {
        var link = "ss://aes-128-gcm:hello@5.6.7.8:9999#plain";
        var p = ShareLinkParser.Parse(link)!;
        Assert.Equal("aes-128-gcm", p.Encryption);
        Assert.Equal("hello", p.IdOrPassword);
        Assert.Equal(9999, p.Port);
    }

    [Fact]
    public void Parses_Shadowsocks_Legacy_FullBase64()
    {
        var inner = "chacha20-ietf-poly1305:legacy@9.9.9.9:443";
        var b64 = Convert.ToBase64String(Encoding.UTF8.GetBytes(inner));
        var link = $"ss://{b64}#legacy-node";
        var p = ShareLinkParser.Parse(link)!;
        Assert.Equal("chacha20-ietf-poly1305", p.Encryption);
        Assert.Equal("legacy", p.IdOrPassword);
        Assert.Equal("9.9.9.9", p.Address);
        Assert.Equal(443, p.Port);
    }

    [Fact]
    public void Rejects_Shadowsocks_With_Plugin()
    {
        var link = "ss://YWVzLTI1Ni1nY206cHc=@1.2.3.4:443?plugin=obfs-local%3Bobfs%3Dhttp#x";
        Assert.Null(ShareLinkParser.Parse(link));
    }

    [Fact]
    public void Parses_UrlSafe_Base64_Vmess_Without_Padding()
    {
        var json = "{\"v\":\"2\",\"ps\":\"pad\",\"add\":\"h.com\",\"port\":\"443\",\"id\":\"i\",\"aid\":\"0\",\"net\":\"tcp\",\"tls\":\"\"}";
        var b64 = ShareLinkParser.EncodeBase64Url(json);
        var p = ShareLinkParser.Parse("vmess://" + b64)!;
        Assert.Equal("h.com", p.Address);
        Assert.Equal(443, p.Port);
    }

    [Fact]
    public void BuildRoundTrip_Preserves_Fields()
    {
        var p = new ServerProfile
        {
            Protocol = ProxyProtocol.Vless,
            Address = "example.org",
            Port = 2053,
            IdOrPassword = "uuid-xyz",
            Security = "reality",
            Sni = "www.yahoo.com",
            Fingerprint = "chrome",
            RealityPublicKey = "PUBKEY123",
            RealityShortId = "01ab",
            SpiderX = "/sp",
            Flow = "xtls-rprx-vision",
            Network = "tcp",
            Remark = "Round Trip"
        };
        var link = ShareLinkParser.Build(p);
        Assert.StartsWith("vless://", link);
        var parsed = ShareLinkParser.Parse(link)!;
        Assert.Equal(p.Address, parsed.Address);
        Assert.Equal(p.Port, parsed.Port);
        Assert.Equal(p.IdOrPassword, parsed.IdOrPassword);
        Assert.Equal(p.Security, parsed.Security);
        Assert.Equal(p.Sni, parsed.Sni);
        Assert.Equal(p.RealityPublicKey, parsed.RealityPublicKey);
        Assert.Equal(p.RealityShortId, parsed.RealityShortId);
        Assert.Equal(p.Flow, parsed.Flow);
        Assert.Equal(p.Remark, parsed.Remark);
    }

    [Fact]
    public void ParseMany_Ignores_Garbage_Lines()
    {
        var text = "not a link\n\nvless://u@h1.com:443?security=tls#A\nhttps://google.com\nvmess://invalid!!!";
        var list = ShareLinkParser.ParseMany(text);
        Assert.Single(list);
        Assert.Equal("h1.com", list[0].Address);
    }

    [Fact]
    public void SplitHostPort_Handles_Ipv6()
    {
        var (host, port) = ShareLinkParser.SplitHostPort("[2606:4700::1]:443");
        Assert.Equal("2606:4700::1", host);
        Assert.Equal(443, port);
        Assert.Equal("[2606:4700::1]", ShareLinkParser.WrapHost("2606:4700::1"));
    }
}
