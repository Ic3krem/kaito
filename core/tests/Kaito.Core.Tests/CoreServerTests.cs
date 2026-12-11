using System.Net;
using System.Net.Sockets;
using System.Net.WebSockets;
using System.Text;
using System.Text.Json;
using Kaito.Core.Calendar;
using Kaito.Core.Protocol;
using Kaito.Core.Settings;
using Kaito.Core.Tasks;

namespace Kaito.Core.Tests;

public sealed class CoreServerTests : IAsyncLifetime
{
    readonly TempDir _dir = new();
    CoreServer _server = null!;

    public Task InitializeAsync()
    {
        _server = new CoreServer(
            new SettingsStore(_dir.File("settings.json")),
            new TaskStore(_dir.File("tasks.json"), TimeProvider.System),
            new CalendarService(_dir.File("calendar.json"), TimeProvider.System, new NoSecrets(), new HttpClient(), (_, _) => null),
            _dir.File("core.json"));
        _server.Start();
        return Task.CompletedTask;
    }

    public async Task DisposeAsync()
    {
        await _server.DisposeAsync();
        _dir.Dispose();
    }

    [Fact]
    public void CoreJson_WrittenAfterStart_WithPortAndToken()
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(_dir.File("core.json")));
        var r = doc.RootElement;
        Assert.Equal(_server.LocalEndpoint.Port, r.GetProperty("port").GetInt32());
        Assert.Equal(_server.Token, r.GetProperty("token").GetString());
        Assert.Equal(Environment.ProcessId, r.GetProperty("pid").GetInt32());
        Assert.True(_server.Token.Length >= 43);
    }

    [Fact]
    public async Task CoreJson_DeletedOnDispose()
    {
        await _server.DisposeAsync();
        Assert.False(File.Exists(_dir.File("core.json")));
    }

    [Fact]
    public void BindsLoopbackOnly() => Assert.Equal(IPAddress.Loopback, _server.LocalEndpoint.Address);

    [Fact]
    public async Task WrongToken_RepliesBadToken_AndKeepsSocketOpen()
    {
        await using var c = await TestClient.Connect(_server);
        var bad = await c.Ask("hello", token: "nope");
        Assert.False(bad.GetProperty("ok").GetBoolean());
        Assert.Equal("bad_token", bad.GetProperty("error").GetString());
        var ok = await c.Ask("hello");
        Assert.True(ok.GetProperty("ok").GetBoolean());
    }

    [Fact]
    public async Task Hello_ReturnsAiFalseOnFreshInstall()
    {
        await using var c = await TestClient.Connect(_server);
        var r = await c.Ask("hello");
        Assert.False(r.GetProperty("data").GetProperty("ai").GetBoolean());
        Assert.Equal(CoreServer.Version, r.GetProperty("data").GetProperty("version").GetString());
    }

    [Fact]
    public async Task TasksAdd_ThenList_RoundTrips()
    {
        await using var c = await TestClient.Connect(_server);
        var add = await c.Ask("tasks.add", """{"title":"<b>x</b> & y","due":"2026-12-09","tag":"work"}""");
        Assert.True(add.GetProperty("ok").GetBoolean());
        var list = await c.Ask("tasks.list");
        var item = Assert.Single(list.GetProperty("data").GetProperty("items").EnumerateArray());
        Assert.Equal("<b>x</b> & y", item.GetProperty("title").GetString());
        Assert.Equal("todo", item.GetProperty("column").GetString());
        Assert.Equal("2026-12-09", item.GetProperty("due").GetString());
        Assert.Equal("work", item.GetProperty("tag").GetString());

        var moved = await c.Ask("tasks.move", $$"""{"id":{{item.GetProperty("id").GetInt64()}},"column":"doing"}""");
        Assert.Equal("doing", moved.GetProperty("data").GetProperty("item").GetProperty("column").GetString());
    }

    [Fact]
    public async Task TasksAdd_TooLong_RepliesTitleTooLong()
    {
        await using var c = await TestClient.Connect(_server);
        var r = await c.Ask("tasks.add", $$"""{"title":"{{new string('a', 501)}}"}""");
        Assert.Equal("title_too_long", r.GetProperty("error").GetString());
    }

    [Fact]
    public async Task TasksMove_UnknownId_RepliesNotFound()
    {
        await using var c = await TestClient.Connect(_server);
        var r = await c.Ask("tasks.move", """{"id":99,"column":"done"}""");
        Assert.Equal("not_found", r.GetProperty("error").GetString());
    }

    [Fact]
    public async Task TasksMove_BadColumn_RepliesBadRequest()
    {
        await using var c = await TestClient.Connect(_server);
        var r = await c.Ask("tasks.move", """{"id":1,"column":"later"}""");
        Assert.Equal("bad_request", r.GetProperty("error").GetString());
    }

    [Fact]
    public async Task SetAi_PushesSettingsChangedToAllClients()
    {
        await using var a = await TestClient.Connect(_server);
        await using var b = await TestClient.Connect(_server);
        await a.Ask("hello");
        await b.Ask("hello");
        var r = await a.Ask("settings.setAi", """{"on":true}""");
        Assert.True(r.GetProperty("ok").GetBoolean());
        foreach (var c in new[] { a, b })
        {
            var ev = await c.Next(m => m.GetProperty("type").GetString() == "event");
            Assert.Equal("settings.changed", ev.GetProperty("name").GetString());
            Assert.True(ev.GetProperty("data").GetProperty("ai").GetBoolean());
        }
    }

    [Fact]
    public async Task AiLimits_PublishCachesAndBroadcasts_RefreshIsRelayed()
    {
        await using var agents = await TestClient.Connect(_server);
        await using var notch = await TestClient.Connect(_server);
        await notch.Ask("hello");
        Assert.Equal(0, (await notch.Ask("ai.limits")).GetProperty("data").GetProperty("limits").GetArrayLength());

        var pub = await agents.Ask("ai.limits.publish", """{"items":[{"id":"claude","status":"ok","session":{"pct":20}}]}""");
        Assert.True(pub.GetProperty("ok").GetBoolean());
        var ev = await notch.Next(m => m.GetProperty("type").GetString() == "event");
        Assert.Equal("ai.limits.changed", ev.GetProperty("name").GetString());
        Assert.Equal(20, ev.GetProperty("data").GetProperty("limits")[0].GetProperty("session").GetProperty("pct").GetInt32());
        Assert.Equal("claude", (await notch.Ask("ai.limits")).GetProperty("data").GetProperty("limits")[0].GetProperty("id").GetString());

        Assert.True((await notch.Ask("ai.limits.refresh", """{"id":"codex"}""")).GetProperty("ok").GetBoolean());
        var rq = await agents.Next(m => m.GetProperty("type").GetString() == "event" && m.GetProperty("name").GetString() == "ai.limits.refreshRequested");
        Assert.Equal("codex", rq.GetProperty("data").GetProperty("id").GetString());
    }

    [Fact]
    public async Task AiLimitsPublish_WithoutItemsArray_RepliesBadRequest()
    {
        await using var c = await TestClient.Connect(_server);
        Assert.Equal("bad_request", (await c.Ask("ai.limits.publish", """{"items":5}""")).GetProperty("error").GetString());
    }

    [Fact]
    public async Task UnknownType_RepliesUnknownType()
    {
        await using var c = await TestClient.Connect(_server);
        Assert.Equal("unknown_type", (await c.Ask("nope")).GetProperty("error").GetString());
    }

    [Fact]
    public async Task BadJson_RepliesBadRequest()
    {
        await using var c = await TestClient.Connect(_server);
        await c.SendRaw("{oops");
        var r = await c.Next(_ => true);
        Assert.Equal("bad_request", r.GetProperty("error").GetString());
    }

    [Fact]
    public async Task BrowserOrigin_Refused()
    {
        var reply = await RawHandshake(
            "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
            "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nOrigin: https://example.com\r\n\r\n");
        Assert.StartsWith("HTTP/1.1 403", reply);
    }

    [Fact]
    public async Task OversizedHandshake_Refused()
    {
        var reply = await RawHandshake("GET / HTTP/1.1\r\nX-Pad: " + new string('a', 9000));
        Assert.DoesNotContain("HTTP/1.1", reply);
    }

    async Task<string> RawHandshake(string request)
    {
        using var tcp = new TcpClient();
        await tcp.ConnectAsync(_server.LocalEndpoint);
        var s = tcp.GetStream();
        try { await s.WriteAsync(Encoding.ASCII.GetBytes(request)); } catch (IOException) { }
        var buf = new byte[1024];
        var sb = new StringBuilder();
        using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(10));
        try
        {
            int n;
            while ((n = await s.ReadAsync(buf, cts.Token)) > 0) sb.Append(Encoding.ASCII.GetString(buf, 0, n));
        }
        catch (IOException) { }
        return sb.ToString();
    }

    sealed class NoSecrets : ISecretStore
    {
        public string? Read(string target) => null;
        public void Write(string target, string secret) { }
        public void Delete(string target) { }
    }

    internal sealed class TestClient : IAsyncDisposable
    {
        readonly ClientWebSocket _ws = new();
        string _token = "";
        int _id;

        public static async Task<TestClient> Connect(CoreServer s)
        {
            var c = new TestClient { _token = s.Token };
            await c._ws.ConnectAsync(new Uri($"ws://127.0.0.1:{s.LocalEndpoint.Port}/"), CancellationToken.None);
            return c;
        }

        public async Task<JsonElement> Ask(string type, string data = "{}", string? token = null)
        {
            var id = "c" + Interlocked.Increment(ref _id);
            await SendRaw($$"""{"v":1,"type":"{{type}}","id":"{{id}}","token":"{{token ?? _token}}","data":{{data}}}""");
            return await Next(m => m.GetProperty("type").GetString() == "reply" && m.GetProperty("id").GetString() == id);
        }

        public Task SendRaw(string json) =>
            _ws.SendAsync(Encoding.UTF8.GetBytes(json), WebSocketMessageType.Text, true, CancellationToken.None);

        readonly List<JsonElement> _skipped = [];

        public async Task<JsonElement> Next(Func<JsonElement, bool> match)
        {
            var i = _skipped.FindIndex(m => match(m));
            if (i >= 0) { var hit = _skipped[i]; _skipped.RemoveAt(i); return hit; }
            using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(5));
            var buf = new byte[256 * 1024];
            while (true)
            {
                int n = 0;
                ValueWebSocketReceiveResult r;
                do { r = await _ws.ReceiveAsync(buf.AsMemory(n), cts.Token); n += r.Count; } while (!r.EndOfMessage);
                var el = JsonDocument.Parse(buf.AsMemory(0, n)).RootElement.Clone();
                if (match(el)) return el;
                _skipped.Add(el);
            }
        }

        public ValueTask DisposeAsync() { _ws.Dispose(); return ValueTask.CompletedTask; }
    }
}
