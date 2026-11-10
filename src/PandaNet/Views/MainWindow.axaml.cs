using System;
using System.Linq;
using System.Threading.Tasks;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using PandaNet.ViewModels;

namespace PandaNet.Views;

public partial class MainWindow : Window
{
    public MainWindow()
    {
        InitializeComponent();
        Opened += (_, _) => (DataContext as MainViewModel)?.AttachWindow(this);
    }

    public MainViewModel? Vm => DataContext as MainViewModel;

    private async void OnAddLinkClick(object? sender, RoutedEventArgs e)
    {
        var vm = Vm;
        if (vm == null) return;

        var text = LinkBox.Text;
        if (!string.IsNullOrWhiteSpace(text))
        {
            vm.ImportLinks(text);
            LinkBox.Text = "";
            return;
        }

        var dialog = new AddLinkDialog();
        var result = await dialog.ShowDialog<string?>(this);
        if (!string.IsNullOrWhiteSpace(result)) vm.ImportLinks(result);
    }

    private async void OnClipboardImportClick(object? sender, RoutedEventArgs e)
    {
        var vm = Vm;
        if (vm == null) return;
        var top = TopLevel.GetTopLevel(this);
        if (top?.Clipboard == null) return;
        try
        {
            var text = await top.Clipboard.GetTextAsync();
            if (string.IsNullOrWhiteSpace(text))
            {
                vm.StatusMessage = "Clipboard is empty — nothing to import";
                return;
            }
            vm.ImportLinks(text);
        }
        catch (Exception ex)
        {
            vm.StatusMessage = "Clipboard read failed: " + ex.Message;
        }
    }

    private void OnServerTapped(object? sender, TappedEventArgs e)
    {
        if ((sender as Border)?.DataContext is ServerItemViewModel item)
            Vm?.SelectServer(item);
    }

    private async void OnSettingsClick(object? sender, RoutedEventArgs e)
    {
        var vm = Vm;
        if (vm == null) return;
        var dlg = new SettingsDialog(vm);
        await dlg.ShowDialog(this);
    }

    private void OnWindowClosing(object? sender, WindowClosingEventArgs e)
    {
        var vm = Vm;
        if (vm?.Settings.HideToTrayOnClose == true)
        {
            e.Cancel = true;
            Hide();
        }
        else
        {
            vm?.DisconnectCleanup();
        }
    }
}
