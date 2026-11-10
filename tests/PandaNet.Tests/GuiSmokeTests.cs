using System;
using System.IO;
using System.Linq;
using Avalonia.Controls;
using Avalonia.Headless.XUnit;
using PandaNet.Models;
using PandaNet.Services;
using PandaNet.ViewModels;
using PandaNet.Views;
using Xunit;

namespace PandaNet.Tests;

public class GuiSmokeTests
{
    private static void ResetAppData()
    {
        if (File.Exists(AppData.ConfigFile)) File.Delete(AppData.ConfigFile);
        AppData.Instance = new AppConfig();
    }

    [AvaloniaFact]
    public void MainWindow_Constructs_With_ViewModel()
    {
        ResetAppData();
        var window = new MainWindow { DataContext = new MainViewModel() };
        Assert.NotNull(window.DataContext);
        var vm = (MainViewModel)window.DataContext!;
        Assert.False(vm.IsConnected);
        Assert.NotNull(vm.Servers);
        window.Close();
        vm.DisconnectCleanup();
    }

    [AvaloniaFact]
    public void MainViewModel_Imports_Links()
    {
        ResetAppData();
        var vm = new MainViewModel();
        var text = new[]
        {
            "vless://uuid-1@1.2.3.4:443?security=tls&sni=a.com&type=tcp#Node A",
            "trojan://pw@5.6.7.8:443#Node B",
            "ss://YWVzLTI1Ni1nY206cHc=@9.9.9.9:8388#Node C"
        };
        var added = vm.ImportLinks(string.Join("\n", text));
        Assert.Equal(3, added);
        Assert.Equal(3, vm.Servers.Count);
        Assert.Equal("Node A", vm.Servers[0].DisplayName);

        // re-import must not duplicate
        var again = vm.ImportLinks(string.Join("\n", text));
        Assert.Equal(0, again);
        Assert.Equal(3, vm.Servers.Count);

        vm.DisconnectCleanup();
    }

    [AvaloniaFact]
    public void SelectServer_Updates_Selection_State()
    {
        ResetAppData();
        var vm = new MainViewModel();
        vm.ImportLinks("vless://uuid-1@1.2.3.4:443?security=tls&sni=a.com&type=tcp#A\nvless://uuid-2@2.2.2.2:443?security=tls#B");
        var first = vm.Servers[0];
        var second = vm.Servers[1];

        vm.SelectServer(first);
        Assert.True(first.IsSelected);
        Assert.False(second.IsSelected);
        Assert.Same(first, vm.SelectedServer);

        vm.SelectServer(second);
        Assert.False(first.IsSelected);
        Assert.True(second.IsSelected);

        vm.DisconnectCleanup();
    }

    [AvaloniaFact]
    public void Settings_Dialog_Constructs()
    {
        ResetAppData();
        var vm = new MainViewModel();
        var dlg = new SettingsDialog(vm);
        Assert.NotNull(dlg.DataContext);
        dlg.Close();
        vm.DisconnectCleanup();
    }

    [AvaloniaFact]
    public void AppData_SaveLoad_RoundTrips()
    {
        ResetAppData();
        var profile = new ServerProfile
        {
            Protocol = ProxyProtocol.Vmess,
            Address = "roundtrip.example.com",
            Port = 12345,
            IdOrPassword = "rt-uuid",
            Remark = "RT"
        };
        AppData.Instance.Profiles.Add(profile);
        AppData.Save();
        AppData.Instance = new AppConfig();
        AppData.Load();
        Assert.Contains(AppData.Instance.Profiles, p => p.Address == "roundtrip.example.com" && p.Remark == "RT");

        // cleanup
        var found = AppData.Instance.Profiles.First(p => p.Address == "roundtrip.example.com");
        AppData.Instance.Profiles.Remove(found);
        AppData.Save();
        ResetAppData();
    }
}
