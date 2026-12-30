using System.Net;
using System.Net.Sockets;
using System.Net.WebSockets;
using System.Text;
using System.Text.Json;
using Kaito.Core.Agents;
using Kaito.Core.Calendar;
using Kaito.Core.Protocol;
using Kaito.Core.Settings;
using Kaito.Core.Tasks;

namespace Kaito.Core.Tests;

public sealed class CoreServerTests : IAsyncLifetime
{
    readonly TempDir _dir = new();
    readonly MemSecrets _secrets = new();
    CoreServer _server = null!;

    public Task InitializeAsync()
    {
        _server = new CoreServer(
            new SettingsStore(_dir.File("settings.json")),
            new TaskStore(_dir.File("tasks.json"), TimeProvider.System),
            new CalendarService(_dir.File("calendar.json"), TimeProvider.System, new NoSecrets(), new HttpClient(), (_, _) => null),
            new KeyStore(_secrets),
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
    public async Task Quit_IsAskedByTheNotch_NotByAgents()
    {
        var asked = 0;
        _server.QuitAsked = () => asked++;
        await using var agents = await TestClient.Connect(_server);
        await agents.Ask("hello", """{"role":"agents"}""");
        Assert.Equal("bad_request", (await agents.Ask("core.quit")).GetProperty("error").GetString());
        Assert.Equal(0, asked);
        await using var ui = await TestClient.Connect(_server);
        Assert.True((await ui.Ask("core.quit")).GetProperty("ok").GetBoolean());
        Assert.Equal(1, asked);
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

    static async Task<TestClient> Agents(CoreServer s)
    {
        var a = await TestClient.Connect(s);
        Assert.True((await a.Ask("hello", """{"role":"agents"}""")).GetProperty("ok").GetBoolean());
        return a;
    }

    static Func<JsonElement, bool> OfType(string type) => m => m.GetProperty("type").GetString() == type;

    [Fact]
    public async Task Agents_hello_tells_ui_clients_agents_are_online()
    {
        await using var ui = await TestClient.Connect(_server);
        await ui.Ask("hello", "{}");
        await using var agents = await Agents(_server);
        var ev = await ui.Next(m => m.GetProperty("type").GetString() == "event" && m.GetProperty("name").GetString() == "agents.online");
        Assert.Equal(JsonValueKind.Object, ev.GetProperty("data").ValueKind);
    }

    [Fact]
    public async Task Relay_forwards_chat_request_and_routes_reply_to_sender()
    {
        await using var agents = await Agents(_server);
        await using var ui = await TestClient.Connect(_server);
        var uiId = await ui.Send("chat.send", """{"chatId":"c1","text":"hi"}""");

        var fwd = await agents.Next(OfType("chat.send"));
        Assert.Equal("hi", fwd.GetProperty("data").GetProperty("text").GetString());
        Assert.False(fwd.TryGetProperty("token", out _));
        var rid = fwd.GetProperty("id").GetString()!;

        var ack = await agents.Ask("relay.reply", $$$"""{"to":"{{{rid}}}","ok":true,"body":{"runId":"x1"}}""");
        Assert.True(ack.GetProperty("ok").GetBoolean());
        var reply = await ui.Next(m => OfType("reply")(m) && m.GetProperty("id").GetString() == uiId);
        Assert.True(reply.GetProperty("ok").GetBoolean());
        Assert.Equal("x1", reply.GetProperty("data").GetProperty("runId").GetString());

        // a reply is delivered once
        Assert.Equal("not_found", (await agents.Ask("relay.reply", $$"""{"to":"{{rid}}","ok":true}""")).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Relay_error_reply_reaches_sender()
    {
        await using var agents = await Agents(_server);
        await using var ui = await TestClient.Connect(_server);
        var uiId = await ui.Send("projects.remove", """{"id":"p9"}""");
        var rid = (await agents.Next(OfType("projects.remove"))).GetProperty("id").GetString();
        await agents.Ask("relay.reply", $$"""{"to":"{{rid}}","ok":false,"error":"not_found"}""");
        var reply = await ui.Next(m => OfType("reply")(m) && m.GetProperty("id").GetString() == uiId);
        Assert.Equal("not_found", reply.GetProperty("error").GetString());
    }

    [Fact]
    public async Task Relay_without_agents_client_returns_ai_off()
    {
        await using var ui = await TestClient.Connect(_server);
        foreach (var t in new[] { "chat.send", "agents.list", "projects.list", "approval.answer" })
            Assert.Equal("ai_off", (await ui.Ask(t)).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Relay_says_when_node_is_missing()
    {
        _server.NodeMissing = () => true;
        await using var ui = await TestClient.Connect(_server);
        Assert.Equal("node_missing", (await ui.Ask("chat.send")).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Agents_disconnect_fails_pending_with_ai_off()
    {
        var agents = await Agents(_server);
        await using var ui = await TestClient.Connect(_server);
        var uiId = await ui.Send("chat.list", """{"projectId":"p1"}""");
        await agents.Next(OfType("chat.list"));
        await agents.DisposeAsync();
        var reply = await ui.Next(m => OfType("reply")(m) && m.GetProperty("id").GetString() == uiId);
        Assert.Equal("ai_off", reply.GetProperty("error").GetString());
        Assert.Equal("ai_off", (await ui.Ask("chat.list")).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Relay_event_from_agents_broadcasts_to_ui_only()
    {
        await using var agents = await Agents(_server);
        await using var ui = await TestClient.Connect(_server);
        await ui.Ask("hello");
        Assert.True((await agents.Ask("relay.event", """{"name":"chat.delta","data":{"chatId":"c1","text":"a"}}""")).GetProperty("ok").GetBoolean());
        var ev = await ui.Next(OfType("event"));
        Assert.Equal("chat.delta", ev.GetProperty("name").GetString());
        Assert.Equal("a", ev.GetProperty("data").GetProperty("text").GetString());

        // ordering probe: the first event the agents client sees must be this one, not chat.delta
        await ui.Ask("ai.limits.refresh", """{"id":null}""");
        Assert.Equal("ai.limits.refreshRequested", (await agents.Next(OfType("event"))).GetProperty("name").GetString());
    }

    [Fact]
    public async Task Relay_event_over_64kb_is_delivered()
    {
        await using var agents = await Agents(_server);
        await using var ui = await TestClient.Connect(_server);
        await ui.Ask("hello");
        var text = new string('x', 100 * 1024);
        Assert.True((await agents.Ask("relay.event", $$$"""{"name":"chat.step","data":{"text":"{{{text}}}"}}""")).GetProperty("ok").GetBoolean());
        Assert.Equal(text.Length, (await ui.Next(OfType("event"))).GetProperty("data").GetProperty("text").GetString()!.Length);
    }

    [Fact]
    public async Task Agents_role_cannot_be_target_of_relay_from_itself()
    {
        await using var agents = await Agents(_server);
        Assert.Equal("bad_request", (await agents.Ask("chat.send", """{"text":"loop"}""")).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Ui_client_cannot_send_relay_reply_or_event()
    {
        await using var agents = await Agents(_server);
        await using var ui = await TestClient.Connect(_server);
        await ui.Send("chat.list");
        var rid = (await agents.Next(OfType("chat.list"))).GetProperty("id").GetString();
        Assert.Equal("bad_request", (await ui.Ask("relay.reply", $$"""{"to":"{{rid}}","ok":true}""")).GetProperty("error").GetString());
        Assert.Equal("bad_request", (await ui.Ask("relay.event", """{"name":"chat.done","data":{}}""")).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Second_agents_hello_replaces_first()
    {
        await using var first = await Agents(_server);
        await using var second = await Agents(_server);
        await using var ui = await TestClient.Connect(_server);
        await ui.Send("agents.list");
        Assert.Equal("agents.list", (await second.Next(OfType("agents.list"))).GetProperty("type").GetString());
        Assert.Equal("bad_request", (await first.Ask("relay.event", """{"name":"chat.done","data":{}}""")).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Hello_unknown_role_is_bad_request()
    {
        await using var c = await TestClient.Connect(_server);
        Assert.Equal("bad_request", (await c.Ask("hello", """{"role":"admin"}""")).GetProperty("error").GetString());
    }

    [Fact]
    public async Task Keys_set_reply_and_event_have_no_value()
    {
        await using var a = await TestClient.Connect(_server);
        await using var b = await TestClient.Connect(_server);
        await b.Ask("hello");
        var set = await a.Ask("keys.set", """{"provider":"openrouter","value":"sk-or-TOPSECRET"}""");
        Assert.True(set.GetProperty("ok").GetBoolean());
        Assert.DoesNotContain("TOPSECRET", set.GetRawText());
        Assert.True(set.GetProperty("data").GetProperty("keys").GetProperty("openrouter").GetBoolean());
        var ev = await b.Next(m => m.GetProperty("type").GetString() == "event" && m.GetProperty("name").GetString() == "keys.changed");
        Assert.DoesNotContain("TOPSECRET", ev.GetRawText());
        Assert.True(ev.GetProperty("data").GetProperty("keys").GetProperty("openrouter").GetBoolean());
        Assert.Equal("sk-or-TOPSECRET", _secrets.Items["Kaito/key/openrouter"]);

        Assert.True((await a.Ask("keys.status")).GetProperty("data").GetProperty("keys").GetProperty("openrouter").GetBoolean());
        await a.Ask("keys.remove", """{"provider":"openrouter"}""");
        Assert.False((await a.Ask("keys.status")).GetProperty("data").GetProperty("keys").GetProperty("openrouter").GetBoolean());
        Assert.Equal("bad_request", (await a.Ask("keys.set", """{"provider":"aws","value":"x"}""")).GetProperty("error").GetString());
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
        reply = await RawHandshake(
            "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
            "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nOrigin: https://kaito-chat.example.evil.com\r\n\r\n");
        Assert.StartsWith("HTTP/1.1 403", reply);
    }

    [Fact]
    public async Task ChatWindowOrigin_Accepted()
    {
        var reply = await RawHandshake(
            "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
            "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n" + $"Origin: {CoreServer.ChatOrigin}\r\n\r\n");
        Assert.StartsWith("HTTP/1.1 101", reply);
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
            while (!sb.ToString().Contains("\r\n\r\n") && (n = await s.ReadAsync(buf, cts.Token)) > 0) sb.Append(Encoding.ASCII.GetString(buf, 0, n));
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
            var id = await Send(type, data, token);
            return await Next(m => m.GetProperty("type").GetString() == "reply" && m.GetProperty("id").GetString() == id);
        }

        /// <summary>Sends without waiting for the reply; returns the request id.</summary>
        public async Task<string> Send(string type, string data = "{}", string? token = null)
        {
            var id = "c" + Interlocked.Increment(ref _id);
            await SendRaw($$"""{"v":1,"type":"{{type}}","id":"{{id}}","token":"{{token ?? _token}}","data":{{data}}}""");
            return id;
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
