using Avalonia.Controls;
using Avalonia.Interactivity;

namespace PandaNet.Views;

public partial class AddLinkDialog : Window
{
    public AddLinkDialog()
    {
        InitializeComponent();
    }

    private void OnSave(object? sender, RoutedEventArgs e) => Close(LinkBox.Text);

    private void OnCancel(object? sender, RoutedEventArgs e) => Close(null);
}
