using System.Text.Json.Serialization;
using Kiro.Core.Calendar;
using Kiro.Core.Protocol;
using Kiro.Core.Settings;
using Kiro.Core.Tasks;

namespace Kiro.Core.Storage;

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase, UseStringEnumConverter = true)]
[JsonSerializable(typeof(SettingsData))]
[JsonSerializable(typeof(TaskFileData))]
[JsonSerializable(typeof(CoreInfo))]
[JsonSerializable(typeof(CalendarFileData))]
public partial class KiroJson : JsonSerializerContext;
