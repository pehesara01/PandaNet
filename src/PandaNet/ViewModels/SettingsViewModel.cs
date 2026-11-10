using System;
using System.Collections.ObjectModel;
using System.Linq;
using System.Threading.Tasks;
using Avalonia.Controls;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PandaNet.Models;
using PandaNet.Services;

namespace PandaNet.ViewModels;

public partial class SettingsViewModel : ObservableObject
{
    private readonly MainViewModel _main;
    private readonly Window _window;

    public AppSettings Settings { get; }

    public ObservableCollection<SubscriptionInfo> Subs { get; } = new();

    public string[] LogLevels { get; } = { "debug", "info", "warning", "error", "none" };

    [ObservableProperty]
    private string _newSubName = "";

    [ObservableProperty]
    private string _newSubUrl = "";

    [ObservableProperty]
    private string _coreInfo = "";

    [ObservableProperty]
    private string _statusNote = "";

    public SettingsViewModel(MainViewModel main, Window window)
    {
        _main = main;
        _window = window;
        Settings = main.Settings;
        CoreInfo = string.IsNullOrEmpty(main.CoreVersion) ? "Not installed" : main.CoreVersion;
        ReloadSubs();
    }

    private void ReloadSubs()
    {
        Subs.Clear();
        foreach (var s in Settings.Subscriptions) Subs.Add(s);
    }

    [RelayCommand]
    private void AddSubscription()
    {
        if (string.IsNullOrWhiteSpace(NewSubUrl)) { StatusNote = "Enter a subscription URL"; return; }
        var sub = new SubscriptionInfo
        {
            Name = string.IsNullOrWhiteSpace(NewSubName) ? "Subscription " + (Subs.Count + 1) : NewSubName.Trim(),
            Url = NewSubUrl.Trim()
        };
        Settings.Subscriptions.Add(sub);
        ReloadSubs();
        NewSubName = "";
        NewSubUrl = "";
        StatusNote = "Subscription added — remember to Save";
    }

    [RelayCommand]
    private void RemoveSubscription(SubscriptionInfo sub)
    {
        Settings.Subscriptions.Remove(sub);
        ReloadSubs();
        StatusNote = "Subscription removed — remember to Save";
    }

    [RelayCommand]
    public void Save()
    {
        AppData.Save();
        _main.OnSettingsChanged();
        _main.AppendLog("[app] Settings saved");
        _window.Close();
    }

    [RelayCommand]
    private void Close() => _window.Close();

    [RelayCommand]
    public async Task DownloadCoreAsync()
    {
        StatusNote = "Downloading Xray core...";
        await _main.DownloadCoreAsync();
        CoreInfo = string.IsNullOrEmpty(_main.CoreVersion) ? "Not installed" : _main.CoreVersion;
        StatusNote = _main.CoreStatus;
    }

    [RelayCommand]
    public async Task CheckUpdateAsync()
    {
        await _main.CheckCoreUpdateAsync();
        CoreInfo = string.IsNullOrEmpty(_main.CoreVersion) ? "Not installed" : _main.CoreVersion;
        StatusNote = _main.CoreStatus;
    }
}
