using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Threading.Tasks;
using PandaNet.Models;

namespace PandaNet.Services;

/// <summary>Fetches subscription URLs and converts them to server profiles.</summary>
public class SubscriptionService
{
    private static readonly HttpClient _http = new() { Timeout = TimeSpan.FromSeconds(30) };

    static SubscriptionService()
    {
        _http.DefaultRequestHeaders.UserAgent.ParseAdd("PandaNet/1.0");
    }

    public async Task<List<ServerProfile>> FetchAsync(SubscriptionInfo sub)
    {
        if (string.IsNullOrWhiteSpace(sub.Url))
            throw new ArgumentException("Subscription URL is empty");
        var text = await _http.GetStringAsync(sub.Url);
        var links = ExtractLinks(text);
        var profiles = ShareLinkParser.ParseMany(links);
        foreach (var p in profiles)
            p.SourceTag = "sub:" + sub.Id;
        return profiles;
    }

    /// <summary>Handles raw lists, base64-encoded lists (with/without padding, url-safe).</summary>
    public static string ExtractLinks(string raw)
    {
        var text = raw?.Trim() ?? "";
        if (text.Length == 0) return "";

        if (!text.Contains("://"))
        {
            try
            {
                text = ShareLinkParser.DecodeBase64(text);
            }
            catch
            {
                // not base64 — keep as-is
            }
        }

        var lines = text.Split(new[] { '\n', '\r' }, StringSplitOptions.RemoveEmptyEntries);
        return string.Join("\n", lines.Select(l => l.Trim()).Where(l => l.Contains("://")));
    }
}
