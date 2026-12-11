using Kaito.Core.Agents;
using Kaito.Core.Calendar;

namespace Kaito.Core.Tests;

sealed class MemSecrets : ISecretStore
{
    public readonly Dictionary<string, string> Items = [];
    public string? Read(string target) => Items.GetValueOrDefault(target);
    public void Write(string target, string secret) => Items[target] = secret;
    public void Delete(string target) => Items.Remove(target);
}

public class KeyStoreTests
{
    [Fact]
    public void KeyStore_status_never_contains_values()
    {
        var mem = new MemSecrets();
        var k = new KeyStore(mem);
        k.Set("openai", "sk-secret-1");
        var status = k.Status();
        Assert.True(status["openai"]);
        Assert.False(status["anthropic"]);
        Assert.Equal(KeyStore.Providers.Length, status.Count);
        Assert.Equal("sk-secret-1", mem.Items["Kaito/key/openai"]);
    }

    [Fact]
    public void KeyStore_rejects_unknown_provider_and_empty_value()
    {
        var k = new KeyStore(new MemSecrets());
        Assert.Throws<ArgumentException>(() => k.Set("aws", "x"));
        Assert.Throws<ArgumentException>(() => k.Set("openai", "  "));
        Assert.Throws<ArgumentException>(() => k.Remove("aws"));
    }

    [Fact]
    public void KeyStore_snapshot_line_has_only_set_keys_and_changed_fires()
    {
        var k = new KeyStore(new MemSecrets());
        var fired = 0;
        k.Changed += () => fired++;
        k.Set("gemini", "g\"1");
        k.Set("openai", "o1");
        k.Remove("openai");
        Assert.Equal(3, fired);
        using var doc = System.Text.Json.JsonDocument.Parse(k.SnapshotLine());
        Assert.Equal("keys", doc.RootElement.GetProperty("type").GetString());
        var keys = doc.RootElement.GetProperty("keys");
        Assert.Equal("g\"1", keys.GetProperty("gemini").GetString());
        Assert.Single(keys.EnumerateObject());
    }
}
