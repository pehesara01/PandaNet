using System;
using System.Runtime.InteropServices;
using Microsoft.Win32;

namespace PandaNet.Services;

/// <summary>Sets/clears the Windows system proxy (WinINET) pointing to local Xray ports.</summary>
public static class SystemProxy
{
    private const string InternetSettings = @"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
    private const int InternetOptionSettingsChanged = 39;
    private const int InternetOptionRefresh = 37;

    public static void Enable(int socksPort, int httpPort)
    {
        if (!OperatingSystem.IsWindows()) return;
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(InternetSettings, writable: true);
            if (key == null) return;
            key.SetValue("ProxyEnable", 1, RegistryValueKind.DWord);
            key.SetValue("ProxyServer",
                $"socks=127.0.0.1:{socksPort};http=127.0.0.1:{httpPort};https=127.0.0.1:{httpPort}");
            key.SetValue("ProxyOverride",
                "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>");
            RefreshWininet();
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine("System proxy enable failed: " + ex.Message);
        }
    }

    public static void Disable()
    {
        if (!OperatingSystem.IsWindows()) return;
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(InternetSettings, writable: true);
            if (key == null) return;
            key.SetValue("ProxyEnable", 0, RegistryValueKind.DWord);
            RefreshWininet();
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine("System proxy disable failed: " + ex.Message);
        }
    }

    private static void RefreshWininet()
    {
        try
        {
            InternetSetOption(IntPtr.Zero, InternetOptionSettingsChanged, IntPtr.Zero, 0);
            InternetSetOption(IntPtr.Zero, InternetOptionRefresh, IntPtr.Zero, 0);
        }
        catch
        {
            // ignore
        }
    }

    [DllImport("wininet.dll", SetLastError = true)]
    private static extern bool InternetSetOption(IntPtr hInternet, int dwOption, IntPtr lpBuffer, int dwBufferLength);
}
