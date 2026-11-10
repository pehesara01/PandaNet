using System;
using CommunityToolkit.Mvvm.ComponentModel;
using PandaNet.Models;

namespace PandaNet.ViewModels;

public partial class ServerItemViewModel : ObservableObject
{
    public ServerProfile Profile { get; }

    public ServerItemViewModel(ServerProfile profile)
    {
        Profile = profile;
    }

    public string DisplayName =>
        string.IsNullOrWhiteSpace(Profile.Remark)
            ? Profile.Address + ":" + Profile.Port
            : Profile.Remark;

    public string EndpointText =>
        Profile.Address + ":" + Profile.Port + "  ·  " +
        (string.IsNullOrWhiteSpace(Profile.Network) ? "tcp" : Profile.Network) +
        (string.IsNullOrWhiteSpace(Profile.Security) || Profile.Security == "none" ? "" : " / " + Profile.Security);

    public string ProtocolBadge => Profile.Protocol switch
    {
        ProxyProtocol.Vless => "VLESS",
        ProxyProtocol.Vmess => "VMESS",
        ProxyProtocol.Trojan => "TROJAN",
        ProxyProtocol.Shadowsocks => "SS",
        _ => "???"
    };

    public bool IsVless => Profile.Protocol == ProxyProtocol.Vless;
    public bool IsVmess => Profile.Protocol == ProxyProtocol.Vmess;
    public bool IsTrojan => Profile.Protocol == ProxyProtocol.Trojan;
    public bool IsSs => Profile.Protocol == ProxyProtocol.Shadowsocks;

    [ObservableProperty]
    private int? _pingMs;

    public string PingText => PingMs.HasValue ? PingMs + " ms" : "--";

    public bool IsPingGood => PingMs.HasValue && PingMs < 300;
    public bool IsPingOk => PingMs.HasValue && PingMs >= 300 && PingMs < 900;
    public bool IsPingBad => PingMs.HasValue && PingMs >= 900;

    partial void OnPingMsChanged(int? value)
    {
        OnPropertyChanged(nameof(PingText));
        OnPropertyChanged(nameof(IsPingGood));
        OnPropertyChanged(nameof(IsPingOk));
        OnPropertyChanged(nameof(IsPingBad));
    }

    [ObservableProperty]
    private bool _isSelected;
}
