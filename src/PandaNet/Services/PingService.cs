using System;
using System.Diagnostics;
using System.Net.Sockets;
using System.Threading.Tasks;

namespace PandaNet.Services;

/// <summary>Simple TCP-connect latency measurement (works for any protocol/host:port).</summary>
public static class PingService
{
    public static async Task<int?> TcpPingAsync(string host, int port, int timeoutMs = 3500, int attempts = 2)
    {
        int? best = null;
        for (int i = 0; i < attempts; i++)
        {
            try
            {
                using var client = new TcpClient();
                var sw = Stopwatch.StartNew();
                var connectTask = client.ConnectAsync(host, port);
                var finished = await Task.WhenAny(connectTask, Task.Delay(timeoutMs));
                if (ReferenceEquals(finished, connectTask) && connectTask.IsCompletedSuccessfully && client.Connected)
                {
                    sw.Stop();
                    var ms = (int)sw.ElapsedMilliseconds;
                    best = best == null ? ms : Math.Min(best.Value, ms);
                }
            }
            catch
            {
                // unreachable — keep trying
            }
        }
        return best;
    }
}
