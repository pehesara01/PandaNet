using System;
using System.IO;
using System.Text.Json;
using PandaNet.Models;

namespace PandaNet.Services;

/// <summary>Application data storage: config.json + xray core directory.</summary>
public static class AppData
{
    private static readonly object _lock = new();
    private static string? _rootDir;

    public static AppConfig Instance { get; internal set; } = new();

    public static string RootDir => _rootDir ??= ResolveRoot();
    public static string CoreDir => Path.Combine(RootDir, "core");
    public static string ConfigFile => Path.Combine(RootDir, "config.json");

    private static string ResolveRoot()
    {
        string baseDir = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        if (string.IsNullOrEmpty(baseDir)) baseDir = Environment.CurrentDirectory;
        var root = Path.Combine(baseDir, "PandaNet");
        Directory.CreateDirectory(root);
        Directory.CreateDirectory(Path.Combine(root, "core"));
        _rootDir = root;
        return root;
    }

    public static void Load()
    {
        try
        {
            if (File.Exists(ConfigFile))
            {
                Instance = JsonSerializer.Deserialize(File.ReadAllText(ConfigFile), AppJsonContext.Default.AppConfig) ?? new AppConfig();
            }
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine("Failed to load config: " + ex.Message);
            Instance = new AppConfig();
        }
    }

    public static void Save()
    {
        lock (_lock)
        {
            try
            {
                Directory.CreateDirectory(RootDir);
                var tmp = ConfigFile + ".tmp";
                File.WriteAllText(tmp, JsonSerializer.Serialize(Instance, AppJsonContext.Default.AppConfig));
                File.Move(tmp, ConfigFile, true);
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine("Failed to save config: " + ex.Message);
            }
        }
    }
}
