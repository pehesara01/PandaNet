using System.Collections.Generic;
using System.Text.Json.Serialization;
using PandaNet.Models;

namespace PandaNet.Services;

/// <summary>
/// Source-generated JSON serializer context — trim-safe (no reflection based serialization).
/// </summary>
[JsonSourceGenerationOptions(WriteIndented = true)]
[JsonSerializable(typeof(AppConfig))]
[JsonSerializable(typeof(Dictionary<string, string>))]
internal partial class AppJsonContext : JsonSerializerContext
{
}
