using System.Buffers.Text;
using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Net.WebSockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Kaito.Core.Agents;
using Kaito.Core.Calendar;
using Kaito.Core.Settings;
using Kaito.Core.Storage;
using Kaito.Core.Tasks;
using static Kaito.Core.Protocol.Messages;

namespace Kaito.Core.Protocol;

public sealed record CoreInfo(int Port, string Token, int Pid, DateTimeOffset Started);

/// <summary>
/// Loopback WebSocket for the notch/office front ends. No web framework: TcpListener, a minimal HTTP upgrade,
/// then System.Net.WebSockets. Browsers are refused (they always send Origin), except Kaito's own chat window
/// (WebView2 page on a virtual host no web site can claim); every message carries the token.
/// </summary>
public sealed class CoreServer : IAsyncDisposable
{
    public const string Version = "0.1.0";
    const int MaxHeader = 8 * 1024;
    const int MaxMessage = 1024 * 1024; // relayed step cards carry up to 64 KB of text, more once JSON-escaped
    static readonly TimeSpan HandshakeTimeout = TimeSpan.FromSeconds(5);

    readonly SettingsStore _settings;
    readonly TaskStore _tasks;
    readonly CalendarService _calendar;
    readonly KeyStore _keys;
    readonly string _coreJson;
    readonly TcpListener _listener = new(IPAddress.Loopback, 0);
    readonly ConcurrentDictionary<Client, byte> _clients = new();
    readonly CancellationTokenSource _stop = new();
    readonly byte[] _tokenBytes;
    Task _accept = Task.CompletedTask;
    // relayed requests waiting for kaito-agents: relay id -> who asked
    readonly ConcurrentDictionary<string, Pending> _pending = new();
    volatile Client? _agents;
    int _relaySeq;
    // AI limits as kaito-agents last published them (raw items array, relayed as is: core does not read the AI tools itself)
    volatile string _limits = "[]";
    int _disposed;

    public CoreServer(SettingsStore settings, TaskStore tasks, CalendarService calendar, KeyStore keys, string coreJsonPath)
    {
        _settings = settings;
        _tasks = tasks;
        _calendar = calendar;
        _keys = keys;
        _coreJson = coreJsonPath;
        Token = Base64Url.EncodeToString(RandomNumberGenerator.GetBytes(32));
        _tokenBytes = Encoding.UTF8.GetBytes(Token);
    }

    public string Token { get; }

    /// <summary>True when kaito-agents could not start (Node.js missing), so requests say that and not "ai_off".</summary>
    public Func<bool>? NodeMissing { get; set; }

    /// <summary>Someone pressed Quit Kaito. Must not block.</summary>
    public Action? QuitAsked { get; set; }
    public IPEndPoint LocalEndpoint => (IPEndPoint)_listener.LocalEndpoint;

    public void Start()
    {
        _listener.Start();
        _settings.AiChanged += OnAiChanged;
        _tasks.Changed += OnTasksChanged;
        _calendar.Changed += OnCalendarChanged;
        _keys.Changed += OnKeysChanged;
        JsonFile.Write(_coreJson, new CoreInfo(LocalEndpoint.Port, Token, Environment.ProcessId, DateTimeOffset.UtcNow),
            KaitoJson.Default.CoreInfo);
        _accept = AcceptLoop();
    }

    public async ValueTask DisposeAsync()
    {
        if (Interlocked.Exchange(ref _disposed, 1) == 1) return;
        _settings.AiChanged -= OnAiChanged;
        _tasks.Changed -= OnTasksChanged;
        _calendar.Changed -= OnCalendarChanged;
        _keys.Changed -= OnKeysChanged;
        _stop.Cancel();
        _listener.Stop();
        foreach (var c in _clients.Keys) c.Ws.Abort();
        await _accept;
        try { File.Delete(_coreJson); } catch (IOException) { }
    }

    void OnAiChanged(bool on) => Broadcast(Event("settings.changed", w => w.WriteBoolean("ai", on)));

    void OnTasksChanged() => Broadcast(Event("tasks.changed", w => w.WriteNumber("dueToday", _tasks.DueTodayCount())));

    void OnCalendarChanged()
    {
        var next = _calendar.Next();
        Broadcast(Event("calendar.changed", w => { w.WritePropertyName("next"); WriteEvent(w, next); }));
    }

    void OnKeysChanged()
    {
        try { Broadcast(Event("keys.changed", WriteKeys)); } catch (IOException) { }
    }

    void WriteKeys(Utf8JsonWriter w)
    {
        w.WriteStartObject("keys");
        foreach (var (p, set) in _keys.Status()) w.WriteBoolean(p, set);
        w.WriteEndObject();
    }

    void Broadcast(byte[] msg, bool uiOnly = false)
    {
        foreach (var c in _clients.Keys)
            if (!(uiOnly && c.IsAgents)) _ = c.SendAsync(msg);
    }

    async Task AcceptLoop()
    {
        while (!_stop.IsCancellationRequested)
        {
            TcpClient tcp;
            try { tcp = await _listener.AcceptTcpClientAsync(_stop.Token); }
            catch (Exception e) when (e is OperationCanceledException or SocketException or ObjectDisposedException) { return; }
            _ = Serve(tcp);
        }
    }

    async Task Serve(TcpClient tcp)
    {
        using var conn = tcp;
        Client? client = null;
        try
        {
            var stream = tcp.GetStream();
            using (var hs = CancellationTokenSource.CreateLinkedTokenSource(_stop.Token))
            {
                hs.CancelAfter(HandshakeTimeout);
                if (!await Handshake(stream, hs.Token)) return;
            }
            var ws = WebSocket.CreateFromStream(stream, new WebSocketCreationOptions
            {
                IsServer = true,
                KeepAliveInterval = TimeSpan.Zero, // loopback: no idle pings, no idle wake-ups
            });
            client = new Client(ws);
            _clients.TryAdd(client, 0);
            await ReceiveLoop(client);
        }
        catch (Exception e) when (e is IOException or WebSocketException or OperationCanceledException or ObjectDisposedException)
        {
        }
        finally
        {
            if (client is not null)
            {
                _clients.TryRemove(client, out _);
                if (client.IsAgents) AgentsGone(client);
                client.Ws.Dispose();
            }
        }
    }

    /// <summary>The chat window's page origin (kaito-notch src/chat/mod.rs maps this host to the chat/ folder).</summary>
    public static readonly string ChatOrigin = OperatingSystem.IsMacOS() ? "kaito-chat://app" : "https://kaito-chat.example";

    static async Task<bool> Handshake(NetworkStream s, CancellationToken ct)
    {
        var buf = new byte[MaxHeader];
        var n = 0;
        int end;
        while ((end = buf.AsSpan(0, n).IndexOf("\r\n\r\n"u8)) < 0)
        {
            if (n == buf.Length) return false; // oversized: drop without a reply
            var r = await s.ReadAsync(buf.AsMemory(n), ct);
            if (r == 0) return false;
            n += r;
        }

        var lines = Encoding.Latin1.GetString(buf, 0, end).Split("\r\n");
        var headers = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var line in lines.AsSpan(1))
        {
            var colon = line.IndexOf(':');
            if (colon <= 0) return await Refuse(s, "400 Bad Request", ct);
            headers[line[..colon].Trim()] = line[(colon + 1)..].Trim();
        }

        if (headers.TryGetValue("Origin", out var origin) && origin != ChatOrigin) return await Refuse(s, "403 Forbidden", ct);
        if (end + 4 != n
            || !lines[0].StartsWith("GET ", StringComparison.Ordinal)
            || !headers.TryGetValue("Upgrade", out var up) || !up.Contains("websocket", StringComparison.OrdinalIgnoreCase)
            || !headers.TryGetValue("Sec-WebSocket-Version", out var ver) || ver != "13"
            || !headers.TryGetValue("Sec-WebSocket-Key", out var key) || key.Length == 0)
            return await Refuse(s, "400 Bad Request", ct);

        var accept = Convert.ToBase64String(SHA1.HashData(Encoding.ASCII.GetBytes(key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11")));
        await s.WriteAsync(Encoding.ASCII.GetBytes(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
            $"Sec-WebSocket-Accept: {accept}\r\n\r\n"), ct);
        return true;
    }

    static async Task<bool> Refuse(NetworkStream s, string status, CancellationToken ct)
    {
        await s.WriteAsync(Encoding.ASCII.GetBytes($"HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"), ct);
        return false;
    }

    async Task ReceiveLoop(Client c)
    {
        var buf = new byte[16 * 1024]; // grows on demand up to MaxMessage
        while (c.Ws.State == WebSocketState.Open)
        {
            var n = 0;
            ValueWebSocketReceiveResult r;
            do
            {
                if (n == buf.Length)
                {
                    if (buf.Length == MaxMessage)
                    {
                        await c.Ws.CloseAsync(WebSocketCloseStatus.MessageTooBig, null, _stop.Token);
                        return;
                    }
                    Array.Resize(ref buf, Math.Min(buf.Length * 2, MaxMessage));
                }
                r = await c.Ws.ReceiveAsync(buf.AsMemory(n), _stop.Token);
                n += r.Count;
            } while (!r.EndOfMessage);

            if (r.MessageType == WebSocketMessageType.Close)
            {
                await c.Ws.CloseOutputAsync(WebSocketCloseStatus.NormalClosure, null, _stop.Token);
                return;
            }
            if (r.MessageType == WebSocketMessageType.Text && Handle(buf.AsMemory(0, n), c) is { } reply) await c.SendAsync(reply);
        }
    }

    /// <summary>The reply, or null when it is sent later (calendar.signIn waits for the browser).</summary>
    byte[]? Handle(ReadOnlyMemory<byte> json, Client client)
    {
        string? id = null;
        try
        {
            using var doc = JsonDocument.Parse(json);
            var root = doc.RootElement;
            if (root.ValueKind != JsonValueKind.Object) return Error(null, "bad_request");
            if (root.TryGetProperty("id", out var idEl) && idEl.ValueKind == JsonValueKind.String) id = idEl.GetString();
            if (!TokenOk(root)) return Error(id, "bad_token");
            if (!root.TryGetProperty("v", out var v) || !v.TryGetInt32(out var ver) || ver != 1
                || !root.TryGetProperty("type", out var typeEl) || typeEl.ValueKind != JsonValueKind.String)
                return Error(id, "bad_request");
            var data = root.TryGetProperty("data", out var d) ? d : default;
            var type = typeEl.GetString()!;
            if (IsRelayed(type)) return Relay(client, id, type, data);

            switch (type)
            {
                case "hello":
                    switch (Str(data, "role", false))
                    {
                        case null or "ui": break;
                        case "agents":
                            client.IsAgents = true; _agents = client; // newest wins
                            // the notch loads agents, projects and approvals once kaito-agents can answer
                            Broadcast(Event("agents.online", _ => { }), uiOnly: true);
                            break;
                        default: return Error(id, "bad_request");
                    }
                    return Ok(id, w => { w.WriteBoolean("ai", _settings.AiEnabled); w.WriteString("version", Version); });
                case "relay.reply":
                    if (!client.IsAgents) return Error(id, "bad_request");
                    var to = Str(data, "to", true)!;
                    var ok = Bool(data, "ok");
                    var body = data.TryGetProperty("body", out var b) ? b : default;
                    var code = ok ? null : Str(data, "error", true);
                    if (ok && body.ValueKind is not (JsonValueKind.Object or JsonValueKind.Undefined or JsonValueKind.Null)) return Error(id, "bad_request");
                    if (!_pending.TryGetValue(to, out var p) || p.Agents != client || !_pending.TryRemove(to, out _)) return Error(id, "not_found");
                    _ = p.Ui.SendAsync(ok ? Ok(p.Id, Props(body)) : Error(p.Id, code!));
                    return Ok(id, null);
                case "relay.event":
                    if (!client.IsAgents || client != _agents) return Error(id, "bad_request");
                    var name = Str(data, "name", true)!;
                    if (!data.TryGetProperty("data", out var evData) || evData.ValueKind != JsonValueKind.Object) return Error(id, "bad_request");
                    Broadcast(Event(name, Props(evData)), uiOnly: true);
                    return Ok(id, null);
                case "core.quit":
                    if (client.IsAgents) return Error(id, "bad_request");
                    QuitAsked?.Invoke();
                    return Ok(id, null);
                case "settings.setAi":
                    _settings.SetAiEnabled(Bool(data, "on"));
                    return Ok(id, w => w.WriteBoolean("ai", _settings.AiEnabled));
                case "tasks.list":
                    var items = _tasks.List();
                    var due = _tasks.DueTodayCount();
                    return Ok(id, w =>
                    {
                        w.WriteStartArray("items");
                        foreach (var t in items) WriteTask(w, t);
                        w.WriteEndArray();
                        w.WriteNumber("dueToday", due);
                    });
                case "tasks.add":
                    var added = _tasks.Add(Str(data, "title", true)!, Date(Str(data, "due", false)), Str(data, "tag", false) ?? "");
                    return Ok(id, w => { w.WritePropertyName("item"); WriteTask(w, added); });
                case "tasks.move":
                    var moved = _tasks.Move(Long(data, "id"), ParseColumn(Str(data, "column", true)));
                    return Ok(id, w => { w.WritePropertyName("item"); WriteTask(w, moved); });
                case "calendar.accounts":
                    var accounts = _calendar.Accounts();
                    return Ok(id, w =>
                    {
                        w.WriteStartArray("accounts");
                        foreach (var a in accounts)
                        {
                            w.WriteStartObject();
                            w.WriteString("provider", a.Provider);
                            w.WriteString("account", a.Account);
                            w.WriteString("status", a.Status);
                            w.WriteEndObject();
                        }
                        w.WriteEndArray();
                        w.WriteStartObject("ready"); // false = no client id yet: the menu shows "Not set up"
                        foreach (var p in (string[])["microsoft", "google", "ics"]) w.WriteBoolean(p, CalendarService.ProviderReady(p));
                        w.WriteEndObject();
                    });
                case "calendar.signIn":
                    var provider = Str(data, "provider", true)!;
                    if (OAuthConfig.For(provider) is not { } cfg) return Error(id, "bad_request");
                    if (!cfg.Ready) return Error(id, "not_setup");
                    _ = SignInReply(client, id, provider);
                    return null;
                case "calendar.signOut":
                    _calendar.SignOut(Str(data, "provider", true)!, Str(data, "account", true)!);
                    return Ok(id, null);
                case "calendar.addIcs":
                    var icsAccount = _calendar.AddIcs(Str(data, "url", true)!);
                    return Ok(id, w => w.WriteString("account", icsAccount));
                case "calendar.range":
                    var events = _calendar.Range(Instant(Str(data, "from", true)), Instant(Str(data, "to", true)));
                    return Ok(id, w =>
                    {
                        w.WriteStartArray("events");
                        foreach (var e in events) WriteEvent(w, e);
                        w.WriteEndArray();
                    });
                case "calendar.add":
                    var allDay = data.ValueKind == JsonValueKind.Object && data.TryGetProperty("allDay", out var ad) && ad.ValueKind == JsonValueKind.True;
                    var local = _calendar.AddLocal(Str(data, "title", true)!, Instant(Str(data, "start", true)), Instant(Str(data, "end", true)),
                        allDay, Str(data, "joinUrl", false), Str(data, "location", false));
                    return Ok(id, w => { w.WritePropertyName("event"); WriteEvent(w, local); });
                case "calendar.remove":
                    _calendar.RemoveLocal(Str(data, "id", true)!);
                    return Ok(id, null);
                case "calendar.next":
                    var next = _calendar.Next();
                    return Ok(id, w => { w.WritePropertyName("event"); WriteEvent(w, next); });
                case "keys.status":
                    return Ok(id, WriteKeys);
                case "keys.set":
                    _keys.Set(Str(data, "provider", true)!, Str(data, "value", true)!);
                    return Ok(id, WriteKeys);
                case "keys.remove":
                    _keys.Remove(Str(data, "provider", true)!);
                    return Ok(id, WriteKeys);
                case "ai.limits":
                    return Ok(id, w => { w.WritePropertyName("limits"); w.WriteRawValue(_limits); });
                case "ai.limits.publish":
                    if (data.ValueKind != JsonValueKind.Object || !data.TryGetProperty("items", out var limitItems) || limitItems.ValueKind != JsonValueKind.Array)
                        return Error(id, "bad_request");
                    var raw = limitItems.GetRawText();
                    _limits = raw;
                    Broadcast(Event("ai.limits.changed", w => { w.WritePropertyName("limits"); w.WriteRawValue(raw); }));
                    return Ok(id, null);
                case "ai.limits.refresh":
                    var which = Str(data, "id", false);
                    Broadcast(Event("ai.limits.refreshRequested", w => { if (which is null) w.WriteNull("id"); else w.WriteString("id", which); }));
                    return Ok(id, null);
                default:
                    return Error(id, "unknown_type");
            }
        }
        catch (Exception e) when (e is JsonException or BadRequest or ArgumentException) { return Error(id, "bad_request"); }
        catch (TaskTitleTooLongException) { return Error(id, "title_too_long"); }
        catch (KeyNotFoundException) { return Error(id, "not_found"); }
        catch (IOException) { return Error(id, "storage"); } // Credential Manager or disk refused the write
    }

    static bool IsRelayed(string type) =>
        type.StartsWith("chat.", StringComparison.Ordinal) || type.StartsWith("agents.", StringComparison.Ordinal) ||
        type.StartsWith("projects.", StringComparison.Ordinal) || type.StartsWith("approval.", StringComparison.Ordinal);

    /// <summary>Forwards a UI request to kaito-agents; its relay.reply is routed back to the sender.</summary>
    byte[]? Relay(Client from, string? id, string type, JsonElement data)
    {
        if (from.IsAgents) return Error(id, "bad_request");
        if (_agents is not { } agents) return Error(id, NodeMissing?.Invoke() == true ? "node_missing" : "ai_off");
        var rid = "r" + Interlocked.Increment(ref _relaySeq);
        _pending[rid] = new Pending(from, id, agents);
        // agents may have dropped between the read above and the add: AgentsGone already ran, so answer here
        if (agents.Ws.State != WebSocketState.Open && _pending.TryRemove(rid, out _)) return Error(id, "ai_off");
        _ = agents.SendAsync(Forward(rid, type, data));
        return null;
    }

    void AgentsGone(Client agents)
    {
        Interlocked.CompareExchange(ref _agents, null, agents);
        foreach (var (rid, p) in _pending)
            if (p.Agents == agents && _pending.TryRemove(rid, out _)) _ = p.Ui.SendAsync(Error(p.Id, "ai_off"));
    }

    sealed record Pending(Client Ui, string? Id, Client Agents);

    async Task SignInReply(Client c, string? id, string provider)
    {
        byte[] reply;
        try
        {
            var account = await _calendar.SignInAsync(provider, _stop.Token);
            reply = Ok(id, w => { w.WriteString("provider", provider); w.WriteString("account", account); });
        }
        catch (OperationCanceledException) { reply = Error(id, "timeout"); }
        catch (OAuthException e) { reply = Error(id, e.Code); }
        catch (Exception e) when (e is HttpRequestException or IOException or System.ComponentModel.Win32Exception or JsonException)
        {
            reply = Error(id, "error");
        }
        await c.SendAsync(reply);
    }

    bool TokenOk(JsonElement root) =>
        root.TryGetProperty("token", out var t) && t.ValueKind == JsonValueKind.String &&
        CryptographicOperations.FixedTimeEquals(Encoding.UTF8.GetBytes(t.GetString()!), _tokenBytes);

    sealed class Client(WebSocket ws)
    {
        readonly SemaphoreSlim _send = new(1, 1);
        public WebSocket Ws { get; } = ws;
        public volatile bool IsAgents;

        public async Task SendAsync(byte[] msg)
        {
            await _send.WaitAsync();
            try
            {
                if (Ws.State == WebSocketState.Open)
                    await Ws.SendAsync(msg, WebSocketMessageType.Text, true, CancellationToken.None);
            }
            catch (Exception e) when (e is WebSocketException or IOException or ObjectDisposedException) { }
            finally { _send.Release(); }
        }
    }
}
