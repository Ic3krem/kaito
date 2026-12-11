using System.Buffers.Text;
using System.Diagnostics;
using System.Net;
using System.Net.Http.Headers;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace Kaito.Core.Calendar;

public sealed record OAuthConfig(
    string Provider, string ClientId, string? ClientSecret, string AuthorizeUrl, string TokenUrl,
    string Scopes, string? RefreshScope, string AccountClaim, string ExtraAuthorizeQuery)
{
    public bool Ready => ClientId.Length > 0;

    public static readonly OAuthConfig Microsoft = new("microsoft", ClientIds.Microsoft, null,
        "https://login.microsoftonline.com/common/oauth2/v2.0/authorize", "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        "openid profile offline_access https://graph.microsoft.com/Calendars.Read",
        "offline_access https://graph.microsoft.com/Calendars.Read", "preferred_username", "&prompt=select_account");

    public static readonly OAuthConfig Google = new("google", ClientIds.Google, ClientIds.GoogleInstalledAppSecret,
        "https://accounts.google.com/o/oauth2/v2/auth", "https://oauth2.googleapis.com/token",
        "openid email https://www.googleapis.com/auth/calendar.readonly",
        null, "email", "&access_type=offline&prompt=consent"); // consent: Google only returns a refresh token on consent

    public static OAuthConfig? For(string provider) => provider switch { "microsoft" => Microsoft, "google" => Google, _ => null };
}

public sealed class OAuthException(string code) : Exception(code)
{
    public string Code => Message;
}

/// <summary>One signed-in account: refresh token in the secret store, access token in memory only.</summary>
public sealed class OAuthAccount(OAuthConfig cfg, string account, ISecretStore secrets, HttpClient http, TimeProvider clock)
{
    readonly SemaphoreSlim _gate = new(1, 1);
    string? _access;
    DateTimeOffset _expires;

    public string Account => account;
    public string Provider => cfg.Provider;

    public static string Target(string provider, string account) => $"Kaito/{provider}/{account}";

    public async Task<string> AccessTokenAsync(CancellationToken ct)
    {
        await _gate.WaitAsync(ct);
        try
        {
            if (_access is not null && clock.GetUtcNow() < _expires) return _access;
            var refresh = secrets.Read(Target(cfg.Provider, account)) ?? throw new SignInNeededException();
            var form = new Dictionary<string, string>
            {
                ["client_id"] = cfg.ClientId, ["grant_type"] = "refresh_token", ["refresh_token"] = refresh,
            };
            if (cfg.RefreshScope is { } scope) form["scope"] = scope;
            if (cfg.ClientSecret is { Length: > 0 } secret) form["client_secret"] = secret;
            using var res = await http.PostAsync(cfg.TokenUrl, new FormUrlEncodedContent(form), ct);
            // invalid_grant (expired, revoked, password changed) and invalid_client both need a new sign-in
            if (res.StatusCode is HttpStatusCode.BadRequest or HttpStatusCode.Unauthorized) throw new SignInNeededException();
            res.EnsureSuccessStatusCode();
            var tok = await Tokens.ReadAsync(res, ct);
            if (tok.Refresh is { } rotated && rotated != refresh) secrets.Write(Target(cfg.Provider, account), rotated);
            _access = tok.Access;
            _expires = clock.GetUtcNow().AddSeconds(Math.Max(0, tok.ExpiresIn - 60));
            return _access;
        }
        finally { _gate.Release(); }
    }

    /// <summary>GET a JSON API with the bearer token; one retry with a fresh token on 401.</summary>
    public async Task<JsonDocument> GetJsonAsync(string url, CancellationToken ct, string? prefer = null)
    {
        for (var attempt = 0; ; attempt++)
        {
            using var req = new HttpRequestMessage(HttpMethod.Get, url);
            req.Headers.Authorization = new AuthenticationHeaderValue("Bearer", await AccessTokenAsync(ct));
            if (prefer is not null) req.Headers.TryAddWithoutValidation("Prefer", prefer);
            using var res = await http.SendAsync(req, ct);
            if (res.StatusCode == HttpStatusCode.Unauthorized)
            {
                _access = null;
                if (attempt == 0) continue;
                throw new SignInNeededException();
            }
            res.EnsureSuccessStatusCode();
            return await JsonDocument.ParseAsync(await res.Content.ReadAsStreamAsync(ct), cancellationToken: ct);
        }
    }
}

/// <summary>Authorization code + PKCE in the default browser, redirect to a one-shot 127.0.0.1 listener (RFC 8252).</summary>
public static class OAuthLoopback
{
    public static async Task<(string Account, string RefreshToken)> SignInAsync(OAuthConfig cfg, HttpClient http, CancellationToken ct)
    {
        var verifier = Base64Url.EncodeToString(RandomNumberGenerator.GetBytes(32));
        var challenge = Base64Url.EncodeToString(SHA256.HashData(Encoding.ASCII.GetBytes(verifier)));
        var state = Base64Url.EncodeToString(RandomNumberGenerator.GetBytes(16));
        var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        try
        {
            var redirect = $"http://127.0.0.1:{((IPEndPoint)listener.LocalEndpoint).Port}";
            var url = $"{cfg.AuthorizeUrl}?client_id={Esc(cfg.ClientId)}&response_type=code&redirect_uri={Esc(redirect)}" +
                      $"&scope={Esc(cfg.Scopes)}&state={state}&code_challenge={challenge}&code_challenge_method=S256{cfg.ExtraAuthorizeQuery}";
            Process.Start(new ProcessStartInfo(url) { UseShellExecute = true })?.Dispose();
            var code = await WaitForCode(listener, state, ct);

            var form = new Dictionary<string, string>
            {
                ["client_id"] = cfg.ClientId, ["grant_type"] = "authorization_code", ["code"] = code,
                ["redirect_uri"] = redirect, ["code_verifier"] = verifier,
            };
            if (cfg.ClientSecret is { Length: > 0 } secret) form["client_secret"] = secret;
            using var res = await http.PostAsync(cfg.TokenUrl, new FormUrlEncodedContent(form), ct);
            if (!res.IsSuccessStatusCode) throw new OAuthException("token_failed");
            var tok = await Tokens.ReadAsync(res, ct);
            if (tok.Refresh is null) throw new OAuthException("no_refresh_token");
            var account = Claim(tok.IdToken, cfg.AccountClaim) ?? throw new OAuthException("no_account");
            return (account, tok.Refresh);
        }
        finally { listener.Stop(); }
    }

    static async Task<string> WaitForCode(TcpListener listener, string state, CancellationToken ct)
    {
        while (true)
        {
            using var tcp = await listener.AcceptTcpClientAsync(ct);
            var stream = tcp.GetStream();
            using var read = CancellationTokenSource.CreateLinkedTokenSource(ct);
            read.CancelAfter(TimeSpan.FromSeconds(10));
            var q = await ReadQuery(stream, read.Token);
            if (q is null || q.GetValueOrDefault("state") != state)
            {
                await Reply(stream, "404 Not Found", "", ct); // favicon, stray tabs, forged callbacks
                continue;
            }
            if (q.TryGetValue("code", out var code))
            {
                await Reply(stream, "200 OK", "Kaito is connected. You can close this tab.", ct);
                return code;
            }
            await Reply(stream, "200 OK", "Sign-in was cancelled. You can close this tab.", ct);
            throw new OAuthException("denied");
        }
    }

    static async Task<Dictionary<string, string>?> ReadQuery(NetworkStream s, CancellationToken ct)
    {
        var buf = new byte[8 * 1024];
        var n = 0;
        while (buf.AsSpan(0, n).IndexOf("\r\n"u8) < 0)
        {
            if (n == buf.Length) return null;
            var r = await s.ReadAsync(buf.AsMemory(n), ct);
            if (r == 0) return null;
            n += r;
        }
        var line = Encoding.ASCII.GetString(buf, 0, buf.AsSpan(0, n).IndexOf("\r\n"u8)).Split(' ');
        if (line is not ["GET", var target, _]) return null;
        var qi = target.IndexOf('?');
        if (qi < 0) return null;
        var q = new Dictionary<string, string>();
        foreach (var kv in target[(qi + 1)..].Split('&'))
            if (kv.Split('=', 2) is [var k, var v]) q[Uri.UnescapeDataString(k)] = Uri.UnescapeDataString(v.Replace('+', ' '));
        return q;
    }

    static Task Reply(NetworkStream s, string status, string text, CancellationToken ct) =>
        s.WriteAsync(Encoding.UTF8.GetBytes(
            $"HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\n{text}"), ct).AsTask();

    static string Esc(string s) => Uri.EscapeDataString(s);

    /// <summary>A claim from the id_token. Not signature-checked: it came straight from the token endpoint over TLS.</summary>
    static string? Claim(string? idToken, string name)
    {
        if (idToken?.Split('.') is not [_, var payload, _]) return null;
        using var doc = JsonDocument.Parse(Base64Url.DecodeFromChars(payload));
        return doc.RootElement.TryGetProperty(name, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;
    }
}

readonly record struct Tokens(string Access, int ExpiresIn, string? Refresh, string? IdToken)
{
    public static async Task<Tokens> ReadAsync(HttpResponseMessage res, CancellationToken ct)
    {
        using var doc = await JsonDocument.ParseAsync(await res.Content.ReadAsStreamAsync(ct), cancellationToken: ct);
        var r = doc.RootElement;
        string? S(string n) => r.TryGetProperty(n, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;
        return new Tokens(
            S("access_token") ?? throw new JsonException("no access_token"),
            r.TryGetProperty("expires_in", out var e) && e.TryGetInt32(out var sec) ? sec : 3600,
            S("refresh_token"), S("id_token"));
    }
}
