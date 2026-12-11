using System.Text.Json.Serialization;
using Kaito.Core.Calendar;
using Kaito.Core.Protocol;
using Kaito.Core.Settings;
using Kaito.Core.Tasks;

namespace Kaito.Core.Storage;

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase, UseStringEnumConverter = true)]
[JsonSerializable(typeof(SettingsData))]
[JsonSerializable(typeof(TaskFileData))]
[JsonSerializable(typeof(CoreInfo))]
[JsonSerializable(typeof(CalendarFileData))]
public partial class KaitoJson : JsonSerializerContext;
