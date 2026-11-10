using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace PandaNet.Services;

/// <summary>Downloads Xray-core releases from GitHub (API first, direct-URL fallback).</summary>
public class CoreDownloader
{
    private const string Repo = "XTLS/Xray-core";
    private static readonly HttpClient _http = new() { Timeout = TimeSpan.FromMinutes(10) };

    static CoreDownloader()
    {
        _http.DefaultRequestHeaders.UserAgent.ParseAdd("PandaNet/1.0");
        _http.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
    }

    public static string AssetName =>
        OperatingSystem.IsWindows() ? "Xray-windows-64.zip"
        : OperatingSystem.IsMacOS() ? "Xray-macos-64.zip"
        : "Xray-linux-64.zip";

    public event Action<string>? Status;
    public event Action<double>? Progress;

    /// <summary>Returns latest version tag (e.g. "25.9.11") or null on failure.</summary>
    public async Task<string?> GetLatestVersionAsync(CancellationToken ct = default)
    {
        try
        {
            using var resp = await _http.GetAsync($"https://api.github.com/repos/{Repo}/releases/latest", ct);
            if (!resp.IsSuccessStatusCode) return null;
            using var doc = await JsonDocument.ParseAsync(await resp.Content.ReadAsStreamAsync(ct), cancellationToken: ct);
            var tag = doc.RootElement.GetProperty("tag_name").GetString();
            return string.IsNullOrWhiteSpace(tag) ? null : tag.TrimStart('v');
        }
        catch
        {
            return null;
        }
    }

    public async Task DownloadLatestAsync(CancellationToken ct = default)
    {
        string url = $"https://github.com/{Repo}/releases/latest/download/{AssetName}";
        string version = "latest";

        try
        {
            using var resp = await _http.GetAsync($"https://api.github.com/repos/{Repo}/releases/latest", ct);
            if (resp.IsSuccessStatusCode)
            {
                using var doc = await JsonDocument.ParseAsync(await resp.Content.ReadAsStreamAsync(ct), cancellationToken: ct);
                var root = doc.RootElement;
                if (root.TryGetProperty("tag_name", out var tagEl))
                    version = tagEl.GetString() ?? version;
                if (root.TryGetProperty("assets", out var assets) && assets.ValueKind == JsonValueKind.Array)
                {
                    foreach (var asset in assets.EnumerateArray())
                    {
                        var name = asset.TryGetProperty("name", out var n) ? n.GetString() : null;
                        if (string.Equals(name, AssetName, StringComparison.OrdinalIgnoreCase))
                        {
                            if (asset.TryGetProperty("browser_download_url", out var u))
                                url = u.GetString() ?? url;
                            break;
                        }
                    }
                }
            }
        }
        catch
        {
            // fall back to direct "latest" URL
        }

        Directory.CreateDirectory(AppData.CoreDir);
        var zipPath = Path.Combine(AppData.CoreDir, "xray-core.zip");

        Status?.Invoke($"Downloading Xray core {version}...");
        using (var resp = await _http.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, ct))
        {
            resp.EnsureSuccessStatusCode();
            var total = resp.Content.Headers.ContentLength ?? -1;
            await using var src = await resp.Content.ReadAsStreamAsync(ct);
            await using var dst = File.Create(zipPath);
            var buffer = new byte[81920];
            long read = 0;
            int n;
            while ((n = await src.ReadAsync(buffer, ct)) > 0)
            {
                await dst.WriteAsync(buffer.AsMemory(0, n), ct);
                read += n;
                if (total > 0) Progress?.Invoke((double)read / total);
            }
        }

        Status?.Invoke("Extracting Xray core...");
        ZipFile.ExtractToDirectory(zipPath, AppData.CoreDir, overwriteFiles: true);
        File.Delete(zipPath);

        var bin = Path.Combine(AppData.CoreDir, OperatingSystem.IsWindows() ? "xray.exe" : "xray");
        if (!OperatingSystem.IsWindows() && File.Exists(bin))
        {
            File.SetUnixFileMode(bin,
                UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute |
                UnixFileMode.GroupRead | UnixFileMode.GroupExecute |
                UnixFileMode.OtherRead | UnixFileMode.OtherExecute);
        }

        Progress?.Invoke(1);
        Status?.Invoke($"Xray core {version} installed.");
    }
}
