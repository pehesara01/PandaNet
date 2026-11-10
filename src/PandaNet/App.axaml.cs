using System;
using System.Threading;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Platform;
using PandaNet.ViewModels;

namespace PandaNet;

public partial class App : Application
{
    private static Mutex? _instanceMutex;

    public override void Initialize()
    {
        AvaloniaXamlLoader.Load(this);
    }

    public override void OnFrameworkInitializationCompleted()
    {
        // Single instance guard (Windows only)
        if (OperatingSystem.IsWindows())
        {
            bool createdNew;
            _instanceMutex = new Mutex(true, "PandaNet_SingleInstance_Mutex", out createdNew);
            if (!createdNew)
            {
                Console.Error.WriteLine("PandaNet is already running.");
                Environment.Exit(0);
                return;
            }
        }

        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            var vm = new MainViewModel();
            var window = new Views.MainWindow { DataContext = vm };
            desktop.MainWindow = window;

            TrySetupTray(vm, desktop);

            desktop.Exit += (s, e) => vm.DisconnectCleanup();
        }

        base.OnFrameworkInitializationCompleted();
    }

    private void TrySetupTray(MainViewModel vm, IClassicDesktopStyleApplicationLifetime desktop)
    {
        try
        {
            using var stream = AssetLoader.Open(new Uri("avares://PandaNet/Assets/icon.ico"));
            var tray = new TrayIcon
            {
                Icon = new WindowIcon(stream),
                ToolTipText = "PandaNet VPN",
                IsVisible = true
            };

            tray.Clicked += (s, e) => vm.ShowMainWindow();

            var menu = new NativeMenu();

            var showItem = new NativeMenuItem("Show PandaNet");
            showItem.Click += (s, e) => vm.ShowMainWindow();
            menu.Add(showItem);

            menu.Add(new NativeMenuItemSeparator());

            var toggleItem = new NativeMenuItem(vm.IsConnected ? "Disconnect" : "Connect");
            toggleItem.Click += (s, e) => _ = vm.ToggleConnectionAsync();
            menu.Add(toggleItem);

            var subsItem = new NativeMenuItem("Refresh Subscriptions");
            subsItem.Click += (s, e) => _ = vm.RefreshSubscriptionsAsync();
            menu.Add(subsItem);

            menu.Add(new NativeMenuItemSeparator());

            var exitItem = new NativeMenuItem("Exit");
            exitItem.Click += (s, e) =>
            {
                vm.DisconnectCleanup();
                desktop.Shutdown();
            };
            menu.Add(exitItem);

            tray.Menu = menu;
            vm.PropertyChanged += (s, e) =>
            {
                if (e.PropertyName == nameof(MainViewModel.IsConnected))
                    toggleItem.Header = vm.IsConnected ? "Disconnect" : "Connect";
            };

            TrayIcon.SetIcons(this, new Avalonia.Controls.TrayIcons { tray });
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine("Tray icon setup failed: " + ex.Message);
        }
    }
}
