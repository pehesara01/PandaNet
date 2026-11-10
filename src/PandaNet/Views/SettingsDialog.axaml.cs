using Avalonia.Controls;
using PandaNet.ViewModels;

namespace PandaNet.Views;

public partial class SettingsDialog : Window
{
    public SettingsDialog()
    {
        InitializeComponent();
    }

    public SettingsDialog(MainViewModel main) : this()
    {
        DataContext = new SettingsViewModel(main, this);
    }
}
