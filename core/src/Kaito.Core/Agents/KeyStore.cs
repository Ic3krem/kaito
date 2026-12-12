using System.Buffers;
using System.Text;
using System.Text.Json;
using Kaito.Core.Calendar;

namespace Kaito.Core.Agents;

/// <summary>
/// API keys for the AI runtimes, in Credential Manager as <c>Kaito/key/&lt;provider&gt;</c>. Values leave this class only
/// through <see cref="SnapshotLine"/>, which the supervisor writes to kaito-agents' stdin; the UI sees set / not set.
/// </summary>
public sealed class KeyStore(ISecretStore secrets)
{
    public static readonly string[] Providers = ["anthropic", "openai", "gemini", "openrouter", "ollama-url"];

    public event Action? Changed;

    public void Set(string provider, string value)
    {
        Check(provider);
        if (string.IsNullOrWhiteSpace(value)) throw new ArgumentException("empty key", nameof(value));
        secrets.Write(Target(provider), value.Trim());
        Changed?.Invoke();
    }

    public void Remove(string provider)
    {
        Check(provider);
        secrets.Delete(Target(provider));
        Changed?.Invoke();
    }

    public IReadOnlyDictionary<string, bool> Status() => Providers.ToDictionary(p => p, p => secrets.Read(Target(p)) is not null);

    /// <summary><c>{"type":"keys","keys":{provider:value}}</c> with only the keys that are set.</summary>
    public string SnapshotLine()
    {
        var buf = new ArrayBufferWriter<byte>(256);
        using (var w = new Utf8JsonWriter(buf))
        {
            w.WriteStartObject();
            w.WriteString("type", "keys");
            w.WriteStartObject("keys");
            foreach (var p in Providers)
                if (secrets.Read(Target(p)) is { } v) w.WriteString(p, v);
            w.WriteEndObject();
            w.WriteEndObject();
        }
        return Encoding.UTF8.GetString(buf.WrittenSpan);
    }

    static string Target(string provider) => "Kaito/key/" + provider;

    static void Check(string provider)
    {
        if (Array.IndexOf(Providers, provider) < 0) throw new ArgumentException("unknown provider", nameof(provider));
    }
}
