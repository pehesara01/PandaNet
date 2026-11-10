using System;
using System.Collections.ObjectModel;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Controls;
using Avalonia.Threading;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PandaNet.Models;
using PandaNet.Services;

namespace PandaNet.ViewModels;

public partial class MainViewModel : ObservableObject
{
    private readonly XrayService _xray = new();
    private readonly CoreDownloader _downloader = new();
    private readonly SubscriptionService _subs = new();
    private IDisposable? _uptimeToken;
    private DateTime _startedAt;
    private Window? _mainWindow;

    public ObservableCollection<ServerItemViewModel> Servers { get; } = new();
    public ObservableCollection<string> LogLines { get; } = new();

    [ObservableProperty]
    private ServerItemViewModel? _selectedServer;

    [ObservableProperty]
    private bool _isConnected;

    [ObservableProperty]
    private bool _isConnecting;

    [ObservableProperty]
    private string _connectButtonText = "CONNECT";

    [ObservableProperty]
    private string _uptimeText = "";

    [ObservableProperty]
    private string _statusMessage = "Ready";

    [ObservableProperty]
    private string _coreStatus = "Checking Xray core...";

    [ObservableProperty]
    private string _coreVersion = "";

    [ObservableProperty]
    private string _localProxyText = "";

    [ObservableProperty]
    private bool _showLogs;

    public AppSettings Settings => AppData.Instance.Settings;

    public MainViewModel()
    {
        AppData.Load();
        _xray.LogLine += AppendLog;
        _xray.ExitedUnexpectedly += OnCoreExited;
        _downloader.Status += s => AppendLog("[core] " + s);
        _downloader.Progress += d => CoreStatus = $"Downloading {d:P0}";
        UpdateLocalProxyText();
        ReloadServers();
        _ = InitializeAsync();
    }

    // ------------------------------------------------------------- startup

    private void ReloadServers()
    {
        Servers.Clear();
        foreach (var p in AppData.Instance.Profiles)
            Servers.Add(new ServerItemViewModel(p));
        var sel = Servers.FirstOrDefault(x => x.Profile.Id == Settings.LastSelectedProfileId)
                  ?? Servers.FirstOrDefault();
        SelectServer(sel);
    }

    private async Task InitializeAsync()
    {
        try
        {
            var version = await _xray.GetCoreVersionAsync();
            CoreVersion = version ?? "";
            if (version == null)
            {
                CoreStatus = "Xray core not installed";
                AppendLog("[core] Xray core not found — downloading automatically...");
                await DownloadCoreAsync();
            }
            else
            {
                CoreStatus = "Core: " + version;
                if (Settings.AutoCheckCoreUpdate)
                    _ = CheckCoreUpdateAsync();
            }
        }
        catch (Exception ex)
        {
            CoreStatus = "Core error";
            AppendLog("[core] " + ex.Message);
        }
    }

    // ------------------------------------------------------------- window

    public void AttachWindow(Window w) => _mainWindow = w;

    public void ShowMainWindow()
    {
        if (_mainWindow == null) return;
        _mainWindow.Show();
        _mainWindow.WindowState = WindowState.Normal;
        _mainWindow.Activate();
    }

    // ------------------------------------------------------------- core management

    public async Task DownloadCoreAsync()
    {
        try
        {
            CoreStatus = "Downloading...";
            await _downloader.DownloadLatestAsync();
            var v = await _xray.GetCoreVersionAsync();
            CoreVersion = v ?? "unknown";
            CoreStatus = "Core: " + CoreVersion;
        }
        catch (Exception ex)
        {
            CoreStatus = "Download failed";
            AppendLog("[core] download failed: " + ex.Message);
        }
    }

    [RelayCommand]
    public async Task CheckCoreUpdateAsync()
    {
        AppendLog("[core] Checking for Xray core updates...");
        var latest = await _downloader.GetLatestVersionAsync();
        if (latest == null)
        {
            AppendLog("[core] Could not reach GitHub to check the latest version.");
            return;
        }
        var local = CoreVersion.Replace("Xray ", "").Trim();
        if (local.Contains(latest))
        {
            AppendLog("[core] Core is up to date (" + latest + ").");
            return;
        }
        AppendLog("[core] Update available: " + latest + " — downloading...");
        await DownloadCoreAsync();
    }

    private void OnCoreExited()
    {
        AppendLog("[conn] Xray process exited unexpectedly.");
        if (IsConnected) DisconnectInternal("Disconnected");
    }

    // ------------------------------------------------------------- connect / disconnect

    [RelayCommand]
    public Task ToggleConnectionAsync() =>
        (IsConnected || IsConnecting) ? DisconnectAsync() : ConnectAsync();

    [RelayCommand]
    public Task DisconnectAsync()
    {
        DisconnectInternal("Disconnected");
        return Task.CompletedTask;
    }

    private void DisconnectInternal(string message)
    {
        if (IsConnected) SystemProxy.Disable();
        _xray.Stop();
        IsConnected = false;
        IsConnecting = false;
        StopUptime();
        StatusMessage = message;
    }

    [RelayCommand]
    public async Task ConnectAsync()
    {
        if (IsConnected || IsConnecting) return;
        if (SelectedServer == null)
        {
            StatusMessage = "Select a server first";
            return;
        }
        if (!_xray.CoreExists)
        {
            StatusMessage = "Xray core missing — downloading...";
            await DownloadCoreAsync();
            if (!_xray.CoreExists) return;
        }

        IsConnecting = true;
        StatusMessage = "Connecting to " + SelectedServer.DisplayName + "...";
        try
        {
            await _xray.StartAsync(SelectedServer.Profile, Settings);
            IsConnected = true;
            _startedAt = DateTime.Now;
            StartUptime();
            StatusMessage = "Connected: " + SelectedServer.DisplayName;
            if (Settings.SetSystemProxyOnConnect)
                SystemProxy.Enable(Settings.SocksPort, Settings.HttpPort);
            Settings.LastSelectedProfileId = SelectedServer.Profile.Id;
            AppData.Save();
            AppendLog("[conn] Connected via " + ConfigGenerator.Describe(SelectedServer.Profile));
        }
        catch (Exception ex)
        {
            StatusMessage = "Connection failed";
            AppendLog("[conn] Failed: " + ex.Message);
            _xray.Stop();
            IsConnected = false;
        }
        finally
        {
            IsConnecting = false;
        }
    }

    [RelayCommand]
    public async Task ConnectBestAsync()
    {
        var ranked = Servers.Where(s => s.PingMs != null).OrderBy(s => s.PingMs).ToList();
        if (ranked.Count == 0)
        {
            await PingAllAsync();
            ranked = Servers.Where(s => s.PingMs != null).OrderBy(s => s.PingMs).ToList();
            if (ranked.Count == 0)
            {
                StatusMessage = "No reachable servers found";
                return;
            }
        }
        SelectServer(ranked[0]);
        await ConnectAsync();
    }

    private void StartUptime()
    {
        StopUptime();
        _uptimeToken = DispatcherTimer.Run(() =>
        {
            UptimeText = (DateTime.Now - _startedAt).ToString(@"hh\:mm\:ss");
            return true;
        }, TimeSpan.FromSeconds(1));
    }

    private void StopUptime()
    {
        _uptimeToken?.Dispose();
        _uptimeToken = null;
        UptimeText = "";
    }

    // ------------------------------------------------------------- servers

    public void SelectServer(ServerItemViewModel? item)
    {
        var old = SelectedServer;
        SelectedServer = item;
        if (old != null) old.IsSelected = false;
        if (item != null) item.IsSelected = true;
    }

    [RelayCommand]
    public void SelectServerCommand(ServerItemViewModel? item) => SelectServer(item);

    public int ImportLinks(string text)
    {
        var profiles = ShareLinkParser.ParseMany(text);
        int added = 0;
        foreach (var p in profiles)
        {
            if (AppData.Instance.Profiles.Any(x => SameEndpoint(x, p))) continue;
            p.SourceTag = "manual";
            AppData.Instance.Profiles.Add(p);
            var vm = new ServerItemViewModel(p);
            Servers.Add(vm);
            if (SelectedServer == null) SelectServer(vm);
            added++;
        }
        AppData.Save();
        StatusMessage = added > 0 ? "Imported " + added + " server(s)" : "No new servers found";
        return added;
    }

    private static bool SameEndpoint(ServerProfile a, ServerProfile b) =>
        a.Address == b.Address && a.Port == b.Port && a.Protocol == b.Protocol && a.IdOrPassword == b.IdOrPassword;

    [RelayCommand]
    public void DeleteServer(ServerItemViewModel item)
    {
        if (SelectedServer == item)
        {
            if (IsConnected) DisconnectInternal("Disconnected");
            SelectServer(null);
        }
        AppData.Instance.Profiles.Remove(item.Profile);
        Servers.Remove(item);
        var next = Servers.FirstOrDefault();
        if (next != null && SelectedServer == null) SelectServer(next);
        AppData.Save();
        StatusMessage = "Server removed";
    }

    // ------------------------------------------------------------- ping

    [RelayCommand]
    public async Task PingAllAsync()
    {
        StatusMessage = "Pinging all servers...";
        var items = Servers.ToList();
        using var gate = new SemaphoreSlim(6);
        var tasks = items.Select(async item =>
        {
            await gate.WaitAsync();
            try
            {
                item.PingMs = await PingService.TcpPingAsync(item.Profile.Address, item.Profile.Port);
            }
            finally
            {
                gate.Release();
            }
        });
        await Task.WhenAll(tasks);
        StatusMessage = "Ping test complete — " + items.Count(i => i.PingMs != null) + "/" + items.Count + " reachable";
    }

    [RelayCommand]
    public async Task PingOneAsync(ServerItemViewModel? item)
    {
        if (item == null) return;
        StatusMessage = "Pinging " + item.DisplayName + "...";
        item.PingMs = await PingService.TcpPingAsync(item.Profile.Address, item.Profile.Port);
        StatusMessage = "Ping complete";
    }

    // ------------------------------------------------------------- subscriptions

    [RelayCommand]
    public async Task RefreshSubscriptionsAsync()
    {
        var subs = Settings.Subscriptions;
        if (subs.Count == 0)
        {
            StatusMessage = "No subscriptions configured";
            return;
        }
        StatusMessage = "Refreshing subscriptions...";
        int total = 0;
        foreach (var sub in subs)
        {
            try
            {
                var profiles = await _subs.FetchAsync(sub);
                var old = AppData.Instance.Profiles.Where(p => p.SourceTag == "sub:" + sub.Id).ToList();
                foreach (var o in old)
                {
                    AppData.Instance.Profiles.Remove(o);
                    var vm = Servers.FirstOrDefault(s => s.Profile == o);
                    if (vm != null) Servers.Remove(vm);
                }
                foreach (var p in profiles)
                {
                    AppData.Instance.Profiles.Add(p);
                    Servers.Add(new ServerItemViewModel(p));
                }
                sub.LastUpdated = DateTime.Now;
                sub.LastCount = profiles.Count;
                total += profiles.Count;
                AppendLog("[sub] " + sub.Name + ": " + profiles.Count + " servers");
            }
            catch (Exception ex)
            {
                AppendLog("[sub] " + sub.Name + " failed: " + ex.Message);
            }
        }
        AppData.Save();
        StatusMessage = "Subscriptions refreshed — " + total + " servers";
    }

    // ------------------------------------------------------------- settings

    public void OnSettingsChanged()
    {
        UpdateLocalProxyText();
        if (IsConnected)
        {
            if (Settings.SetSystemProxyOnConnect)
                SystemProxy.Enable(Settings.SocksPort, Settings.HttpPort);
            else
                SystemProxy.Disable();
        }
    }

    private void UpdateLocalProxyText() =>
        LocalProxyText = $"SOCKS :{Settings.SocksPort}   HTTP :{Settings.HttpPort}";

    // ------------------------------------------------------------- logging / exit

    public void AppendLog(string line)
    {
        var ts = DateTime.Now.ToString("HH:mm:ss");
        if (Dispatcher.UIThread.CheckAccess())
            AddLog(ts + "  " + line);
        else
            Dispatcher.UIThread.Post(() => AddLog(ts + "  " + line));
    }

    private void AddLog(string line)
    {
        LogLines.Add(line);
        while (LogLines.Count > 400)
            LogLines.RemoveAt(0);
    }

    public void DisconnectCleanup()
    {
        try
        {
            if (IsConnected) SystemProxy.Disable();
            _xray.Stop();
        }
        catch
        {
            // ignore on exit
        }
    }
}
