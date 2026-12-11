namespace Kaito.Core.Tests;

[Collection("CorePaths")]
public class SingleInstanceTests
{
    [Fact]
    public void SecondAcquire_Fails_UntilFirstReleased()
    {
        Assert.True(SingleInstance.TryAcquire(out var first));
        Assert.False(SingleInstance.TryAcquire(out _));
        first.Dispose();
        Assert.True(SingleInstance.TryAcquire(out var again));
        again.Dispose();
    }

    [Fact]
    public async Task SecondInstance_ExitsWithCode3_AndLeavesCoreJson()
    {
        using var d = new TempDir();
        CorePaths.UseRoot(d.Path);
        File.WriteAllText(CorePaths.CoreJson, "first instance");
        Assert.True(SingleInstance.TryAcquire(out var first));
        try
        {
            Assert.Equal(3, await Program.Main([]));
            Assert.Equal("first instance", File.ReadAllText(CorePaths.CoreJson));
        }
        finally { first.Dispose(); }
    }
}
