using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using PandaNet.Models;

namespace PandaNet.Services;

/// <summary>Manages the xray-core process lifecycle.</summary>
public class XrayService : IDisposable
{
    private Process? _proc;
    private bool _stopping;

    public event Action<string>? LogLine;
    public event Action? ExitedUnexpectedly;

    public bool IsRunning => _proc != null && !_proc.HasExited;

    public string CorePath =>
        Path.Combine(AppData.CoreDir, OperatingSystem.IsWindows() ? "xray.exe" : "xray");

    public string ConfigPath => Path.Combine(AppData.CoreDir, "config.json");

    public bool CoreExists => File.Exists(CorePath);

    public async Task StartAsync(ServerProfile profile, AppSettings settings)
    {
        Stop();

        if (!CoreExists)
            throw new InvalidOperationException("Xray core is not installed. Download it from Settings.");

        Directory.CreateDirectory(AppData.CoreDir);
        var configJson = ConfigGenerator.BuildClientConfig(profile, settings);
        File.WriteAllText(ConfigPath, configJson);

        var psi = new ProcessStartInfo
        {
            FileName = CorePath,
            Arguments = $"run -c \"{ConfigPath}\"",
            WorkingDirectory = AppData.CoreDir,
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true
        };

        _stopping = false;
        _proc = new Process { StartInfo = psi, EnableRaisingEvents = true };
        _proc.OutputDataReceived += (_, e) => { if (!string.IsNullOrEmpty(e.Data)) LogLine?.Invoke(e.Data); };
        _proc.ErrorDataReceived += (_, e) => { if (!string.IsNullOrEmpty(e.Data)) LogLine?.Invoke(e.Data); };
        _proc.Exited += (_, _) =>
        {
            if (!_stopping)
            {
                LogLine?.Invoke("[xray] core process exited");
                ExitedUnexpectedly?.Invoke();
            }
        };

        LogLine?.Invoke("[xray] starting: " + ConfigGenerator.Describe(profile));
        _proc.Start();
        _proc.BeginOutputReadLine();
        _proc.BeginErrorReadLine();

        // Give it a moment to fail on bad config
        await Task.Delay(900);
        if (_proc.HasExited)
            throw new Exception($"Xray exited immediately (code {_proc.ExitCode}). Check Logs for details.");
    }

    public void Stop()
    {
        _stopping = true;
        try
        {
            if (_proc != null && !_proc.HasExited)
            {
                _proc.Kill(entireProcessTree: true);
                _proc.WaitForExit(3000);
                LogLine?.Invoke("[xray] core stopped");
            }
        }
        catch (Exception ex)
        {
            LogLine?.Invoke("[xray] stop error: " + ex.Message);
        }
        finally
        {
            _proc?.Dispose();
            _proc = null;
        }
    }

    public async Task<string?> GetCoreVersionAsync()
    {
        if (!CoreExists) return null;
        try
        {
            var psi = new ProcessStartInfo
            {
                FileName = CorePath,
                Arguments = "version",
                WorkingDirectory = AppData.CoreDir,
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true
            };
            using var proc = Process.Start(psi);
            if (proc == null) return null;
            var output = await proc.StandardOutput.ReadToEndAsync();
            await proc.WaitForExitAsync();
            var line = output.Split('\n')
                .Select(l => l.Trim())
                .FirstOrDefault(l => l.StartsWith("Xray", StringComparison.OrdinalIgnoreCase));
            return line;
        }
        catch
        {
            return null;
        }
    }

    public void Dispose() => Stop();
}
