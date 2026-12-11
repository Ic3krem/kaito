namespace Kaito.Core.Tests;

[Collection("CorePaths")]
public class SmokeTests
{
    [Fact]
    public void CorePaths_UseRoot_PointsEverythingUnderRoot()
    {
        var tmp = Path.Combine(Path.GetTempPath(), "kaito-" + Guid.NewGuid().ToString("N"));
        CorePaths.UseRoot(tmp);
        Assert.Equal(tmp, CorePaths.DataDir);
        Assert.Equal(Path.Combine(tmp, "core.json"), CorePaths.CoreJson);
        Assert.Equal(Path.Combine(tmp, "settings.json"), CorePaths.SettingsFile);
        Assert.Equal(Path.Combine(tmp, "tasks.json"), CorePaths.TasksFile);
    }
}
