using Kaito.Core.Settings;

namespace Kaito.Core.Tests;

public class SettingsStoreTests
{
    [Fact]
    public void FreshFile_AiIsOff()
    {
        using var d = new TempDir();
        Assert.False(new SettingsStore(d.File("settings.json")).AiEnabled);
    }

    [Fact]
    public void SetAiEnabled_PersistsAcrossReopen()
    {
        using var d = new TempDir();
        new SettingsStore(d.File("settings.json")).SetAiEnabled(true);
        Assert.True(new SettingsStore(d.File("settings.json")).AiEnabled);
    }

    [Fact]
    public void CorruptFile_RenamedBad_AiOff()
    {
        using var d = new TempDir();
        File.WriteAllText(d.File("settings.json"), "{not json");
        var s = new SettingsStore(d.File("settings.json"));
        Assert.False(s.AiEnabled);
        Assert.Equal("{not json", File.ReadAllText(d.File("settings.json.bad")));
    }

    [Fact]
    public void Write_LeavesNoTmpFile()
    {
        using var d = new TempDir();
        new SettingsStore(d.File("settings.json")).SetAiEnabled(true);
        Assert.Equal(new[] { "settings.json" }, Directory.GetFiles(d.Path).Select(Path.GetFileName));
    }

    [Fact]
    public void SetAiEnabled_SameValue_DoesNotRaiseEvent()
    {
        using var d = new TempDir();
        var s = new SettingsStore(d.File("settings.json"));
        var n = 0;
        s.AiChanged += _ => n++;
        s.SetAiEnabled(false);
        Assert.Equal(0, n);
    }

    [Fact]
    public void SetAiEnabled_Change_RaisesOnce()
    {
        using var d = new TempDir();
        var s = new SettingsStore(d.File("settings.json"));
        var got = new List<bool>();
        s.AiChanged += got.Add;
        s.SetAiEnabled(true);
        Assert.Equal(new[] { true }, got);
    }
}
