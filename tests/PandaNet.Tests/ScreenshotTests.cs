using System;
using System.IO;
using Avalonia.Headless;
using Avalonia.Headless.XUnit;
using PandaNet.Models;
using PandaNet.Services;
using PandaNet.ViewModels;
using PandaNet.Views;
using Xunit;

namespace PandaNet.Tests;

public class ScreenshotTests
{
    [AvaloniaFact]
    public void Captures_MainWindow_Screenshot()
    {
        if (File.Exists(AppData.ConfigFile)) File.Delete(AppData.ConfigFile);
        AppData.Instance = new AppConfig();

        var vm = new MainViewModel();
        vm.ImportLinks(string.Join("\n", new[]
        {
            "vless://11111111-2222-3333-4444-555555555555@104.21.19.66:443?security=reality&sni=www.microsoft.com&fp=chrome&pbk=SbVKOEMjK0sIlbwg4akyBg5mL5KZrwED1kLtvREsIdw&sid=abcd&type=tcp&flow=xtls-rprx-vision#USA%20-%20Los%20Angeles%20(Reality)",
            "trojan://mysecret@uk1.example.net:443?security=tls&sni=uk1.example.net#UK%20-%20London",
            "ss://YWVzLTI1Ni1nY206cHc=@sg.example.org:8388#Singapore",
            "vless://33333333-2222-3333-4444-555555555555@jp.example.com:2053?security=tls&sni=jp.example.com&type=ws&path=%2Fws&host=cdn.jp.example.com#Japan%20-%20Tokyo%20(WS%2BTC)"
        }));

        var window = new MainWindow { DataContext = vm };
        window.Show();
        window.Width = 1000;
        window.Height = 680;

        using var bitmap = window.CaptureRenderedFrame();
        Assert.NotNull(bitmap);

        var path = Environment.GetEnvironmentVariable("PANDANET_SCREENSHOT")
                   ?? "/home/z/my-project/work/samples/ui-main.png";
        bitmap.Save(path);
        Assert.True(File.Exists(path) && new FileInfo(path).Length > 1000);

        window.Close();
        vm.DisconnectCleanup();
    }
}
