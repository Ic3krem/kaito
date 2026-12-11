using Kaito.Core.Storage;

namespace Kaito.Core.Settings;

public sealed record SettingsData(bool AiEnabled = false);

/// <summary>User settings, including the AI switch (off on first run).</summary>
public sealed class SettingsStore
{
    readonly string _path;
    readonly Lock _gate = new();
    SettingsData _data;

    public SettingsStore(string path)
    {
        _path = path;
        _data = JsonFile.Read(path, KaitoJson.Default.SettingsData, () => new SettingsData());
    }

    public bool AiEnabled { get { lock (_gate) return _data.AiEnabled; } }

    public event Action<bool>? AiChanged;

    public void SetAiEnabled(bool on)
    {
        lock (_gate)
        {
            if (_data.AiEnabled == on) return;
            _data = _data with { AiEnabled = on };
            JsonFile.Write(_path, _data, KaitoJson.Default.SettingsData);
        }
        AiChanged?.Invoke(on);
    }
}
