using Kaito.Core.Calendar;

namespace Kaito.Core.Tests;

public class MacTests
{
    [Fact]
    public void Path_ShellFirst_EachFolderOnce()
    {
        Assert.Equal("/Users/a/.nvm/bin:/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin:/Users/a/.local/bin:/usr/sbin:/sbin",
            MacEnvironment.Merge("/Users/a/.nvm/bin:/usr/bin", "/usr/bin:/bin", "/Users/a"));
        Assert.StartsWith("/opt/homebrew/bin:", MacEnvironment.Merge(null, null, "/Users/a"));
    }

    [Fact]
    public void ShellAnswer_IgnoresGreetings()
    {
        Assert.Equal("/a:/b", MacEnvironment.Between("Welcome!\n__kaito_path__\n/a:/b\n__kaito_path__\nbye"));
        Assert.Null(MacEnvironment.Between("command not found"));
    }

    [Fact]
    public void Keychain_WriteReadReplaceDelete()
    {
        if (!OperatingSystem.IsMacOS()) return;
        var store = new KeychainStore();
        var name = $"kaito-test-{Guid.NewGuid():N}";
        Assert.Null(store.Read(name));
        try
        {
            store.Write(name, "first");
            store.Write(name, "zweites ü 🙂");
            Assert.Equal("zweites ü 🙂", store.Read(name));
        }
        finally { store.Delete(name); }
        Assert.Null(store.Read(name));
        store.Delete(name); // none there: fine
    }

    [Fact]
    public async Task Path_FromTheRealShell()
    {
        if (!OperatingSystem.IsMacOS()) return;
        await MacEnvironment.PrepareAsync();
        Assert.Contains("/usr/bin", Environment.GetEnvironmentVariable("PATH")!.Split(':'));
    }
}
