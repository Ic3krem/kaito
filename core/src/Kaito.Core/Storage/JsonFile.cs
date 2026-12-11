using System.Text.Json;
using System.Text.Json.Serialization.Metadata;

namespace Kaito.Core.Storage;

/// <summary>Small JSON files: atomic writes, corrupt files kept aside as .bad.</summary>
public static class JsonFile
{
    public static T Read<T>(string path, JsonTypeInfo<T> info, Func<T> empty)
    {
        if (!File.Exists(path)) return empty();
        try
        {
            using var f = File.OpenRead(path);
            return JsonSerializer.Deserialize(f, info) ?? empty();
        }
        catch (JsonException)
        {
            File.Move(path, path + ".bad", overwrite: true);
            return empty();
        }
    }

    public static void Write<T>(string path, T value, JsonTypeInfo<T> info)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        var tmp = path + ".tmp";
        using (var f = File.Create(tmp))
        {
            JsonSerializer.Serialize(f, value, info);
            f.Flush(flushToDisk: true);
        }
        File.Move(tmp, path, overwrite: true);
    }
}
