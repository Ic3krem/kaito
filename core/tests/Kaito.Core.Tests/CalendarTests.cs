using System.Net;
using System.Text;
using Kaito.Core.Calendar;
using Kaito.Core.Protocol;
using Kaito.Core.Settings;
using Kaito.Core.Tasks;

namespace Kaito.Core.Tests;

public sealed class CalendarTests : IDisposable
{
    static readonly DateTimeOffset Now = new(2026, 12, 10, 8, 0, 0, TimeSpan.Zero);
    readonly TempDir _dir = new();
    readonly FakeSecrets _secrets = new();
    readonly FixedClock _clock = FixedClock.Utc8(Now);

    public void Dispose() => _dir.Dispose();

    static CalendarEvent Ev(string title, int startH, int endH, string provider = "ics", bool allDay = false, string? join = null) =>
        new(title, provider, "a", title, Now.AddHours(startH), Now.AddHours(endH), allDay, join, null);

    static HttpClient Http(Func<HttpRequestMessage, HttpResponseMessage> f) => new(new FakeHttp(f));

    static HttpResponseMessage Json(string json, HttpStatusCode code = HttpStatusCode.OK) =>
        new(code) { Content = new StringContent(json, Encoding.UTF8, "application/json") };

    static HttpResponseMessage TokenOk() => Json("""{"access_token":"at","expires_in":3600,"token_type":"Bearer"}""");

    OAuthAccount Auth(OAuthConfig cfg, HttpClient http)
    {
        _secrets.Write(OAuthAccount.Target(cfg.Provider, "me@x.com"), "rt");
        return new OAuthAccount(cfg, "me@x.com", _secrets, http, _clock);
    }

    [Fact]
    public async Task Graph_ParsesJoinUrl()
    {
        string? prefer = null, auth = null;
        var http = Http(r =>
        {
            if (r.RequestUri!.Host == "login.microsoftonline.com") return TokenOk();
            prefer = r.Headers.GetValues("Prefer").Single();
            auth = r.Headers.Authorization?.ToString();
            return Json("""
                {"value":[
                  {"id":"g1","subject":"Sync","start":{"dateTime":"2026-12-10T15:00:00.0000000","timeZone":"UTC"},
                   "end":{"dateTime":"2026-12-10T15:30:00.0000000","timeZone":"UTC"},"isAllDay":false,"isCancelled":false,
                   "onlineMeeting":{"joinUrl":"https://teams.microsoft.com/l/meetup-join/abc"},"location":{"displayName":"Room 1"}},
                  {"id":"g2","subject":"Gone","start":{"dateTime":"2026-12-10T16:00:00"},"end":{"dateTime":"2026-12-10T17:00:00"},
                   "isAllDay":false,"isCancelled":true,"onlineMeeting":null,"location":{"displayName":""}}
                ]}
                """);
        });
        var evs = await new GraphProvider(Auth(OAuthConfig.Microsoft, http)).FetchAsync(Now, Now.AddDays(1), default);
        var e = Assert.Single(evs);
        Assert.Equal(("Sync", "microsoft", "me@x.com"), (e.Title, e.Provider, e.Account));
        Assert.Equal(new DateTimeOffset(2026, 12, 10, 15, 0, 0, TimeSpan.Zero), e.Start);
        Assert.Equal("https://teams.microsoft.com/l/meetup-join/abc", e.JoinUrl);
        Assert.Equal("Room 1", e.Location);
        Assert.Equal("outlook.timezone=\"UTC\"", prefer);
        Assert.Equal("Bearer at", auth);
    }

    [Fact]
    public async Task Google_ParsesHangoutLink()
    {
        var http = Http(r => r.RequestUri!.Host == "oauth2.googleapis.com" ? TokenOk() : Json("""
            {"items":[
              {"id":"a","status":"confirmed","summary":"Meet","start":{"dateTime":"2026-12-10T09:00:00-05:00"},
               "end":{"dateTime":"2026-12-10T10:00:00-05:00"},"hangoutLink":"https://meet.google.com/abc-defg-hij"},
              {"id":"b","status":"confirmed","summary":"Zoom","start":{"dateTime":"2026-12-10T11:00:00Z"},"end":{"dateTime":"2026-12-10T12:00:00Z"},
               "conferenceData":{"entryPoints":[{"entryPointType":"phone","uri":"tel:+1"},{"entryPointType":"video","uri":"https://zoom.us/j/1"}]}},
              {"id":"c","status":"confirmed","start":{"date":"2026-12-11"},"end":{"date":"2026-12-12"}},
              {"id":"d","status":"cancelled"}
            ]}
            """));
        var evs = await new GoogleProvider(Auth(OAuthConfig.Google, http)).FetchAsync(Now, Now.AddDays(1), default);
        Assert.Equal(3, evs.Count);
        Assert.Equal("https://meet.google.com/abc-defg-hij", evs[0].JoinUrl);
        Assert.Equal(new DateTimeOffset(2026, 12, 10, 14, 0, 0, TimeSpan.Zero), evs[0].Start);
        Assert.Equal("https://zoom.us/j/1", evs[1].JoinUrl);
        Assert.True(evs[2].AllDay);
        Assert.Equal("(No title)", evs[2].Title);
    }

    [Fact]
    public async Task NonHttpsJoinUrl_Dropped()
    {
        var http = Http(r => r.RequestUri!.Host == "login.microsoftonline.com" ? TokenOk() : Json("""
            {"value":[{"id":"g1","subject":"S","start":{"dateTime":"2026-12-10T15:00:00"},"end":{"dateTime":"2026-12-10T16:00:00"},
              "isAllDay":false,"onlineMeeting":{"joinUrl":"javascript:alert(1)"}}]}
            """));
        var evs = await new GraphProvider(Auth(OAuthConfig.Microsoft, http)).FetchAsync(Now, Now.AddDays(1), default);
        Assert.Null(Assert.Single(evs).JoinUrl);
        Assert.Null(CalendarEvent.SafeJoin("http://zoom.us/j/1"));
        Assert.Null(CalendarEvent.SafeJoin("/relative"));
    }

    [Fact]
    public void Next_SkipsEnded_PicksSoonest_AcrossProviders()
    {
        var evs = new[]
        {
            Ev("ended", -2, -1, "microsoft"),
            Ev("later", 3, 4, "google"),
            Ev("all day", -1, 20, "ics", allDay: true),
            Ev("soon", 1, 2, "ics"),
        };
        Assert.Equal("soon", CalendarService.PickNext(evs, Now)!.Title);
        Assert.Equal("ongoing", CalendarService.PickNext([.. evs, Ev("ongoing", -1, 1, "google")], Now)!.Title);
        Assert.Null(CalendarService.PickNext([Ev("ended", -2, -1)], Now));
    }

    CalendarService Service(Func<string, string, ICalendarProvider?>? make = null, HttpClient? http = null) =>
        new(_dir.File("calendar.json"), _clock, _secrets, http ?? Http(_ => new HttpResponseMessage(HttpStatusCode.NotFound)), make);

    [Fact]
    public async Task ProviderError_KeepsCache_SetsStatus()
    {
        var p = new FakeProvider { Fetch = () => [Ev("a", 1, 2)] };
        using var svc = Service((_, _) => p);
        await svc.AddAccount("ics", "cal-1");
        Assert.Equal("ok", svc.Accounts().Single().Status);

        p.Fetch = () => throw new HttpRequestException("offline");
        await svc.RefreshAllAsync();
        Assert.Equal("error", svc.Accounts().Single().Status);
        Assert.Equal("a", Assert.Single(svc.Range(Now, Now.AddDays(1))).Title);

        using var reloaded = Service((_, _) => p); // cache survives a restart
        Assert.Equal("a", Assert.Single(reloaded.Range(Now, Now.AddDays(1))).Title);
    }

    [Fact]
    public async Task ExpiredToken_SignInNeeded()
    {
        _secrets.Write(OAuthAccount.Target("microsoft", "me@x.com"), "old-rt");
        var http = Http(r => Json("""{"error":"invalid_grant"}""", HttpStatusCode.BadRequest));
        using var svc = Service(http: http);
        await svc.AddAccount("microsoft", "me@x.com");
        Assert.Equal("signin_needed", svc.Accounts().Single().Status);
    }

    [Fact]
    public async Task AddIcs_RejectsHttp()
    {
        using var svc = Service((_, _) => new FakeProvider());
        Assert.Throws<ArgumentException>(() => svc.AddIcs("http://example.com/cal.ics"));
        Assert.Throws<ArgumentException>(() => svc.AddIcs("file:///c:/cal.ics"));
        Assert.Empty(svc.Accounts());
        var account = svc.AddIcs("https://example.com/cal.ics?key=secret");
        Assert.StartsWith("example.com-", account);
        Assert.DoesNotContain("secret", File.ReadAllText(_dir.File("calendar.json")));
        Assert.Equal("https://example.com/cal.ics?key=secret", _secrets.Read(IcsProvider.Target(account)));
        await svc.RefreshAllAsync();
    }

    [Fact]
    public async Task CalendarChanged_PushedOnNewData()
    {
        var p = new FakeProvider { Fetch = () => [Ev("a", 1, 2)] };
        using var svc = Service((_, _) => p);
        var changes = 0;
        svc.Changed += () => changes++;
        await svc.AddAccount("ics", "cal-1");
        var afterAdd = changes;
        await svc.RefreshAllAsync(); // same data: no push
        Assert.Equal(afterAdd, changes);

        await using var server = new CoreServer(new SettingsStore(_dir.File("s.json")), new TaskStore(_dir.File("t.json"), _clock),
            svc, new Kaito.Core.Agents.KeyStore(new MemSecrets()), _dir.File("core.json"));
        server.Start();
        await using var c = await CoreServerTests.TestClient.Connect(server);
        Assert.True((await c.Ask("hello")).GetProperty("ok").GetBoolean());
        p.Fetch = () => [Ev("b", 2, 3, join: "https://zoom.us/j/9")];
        await svc.RefreshAllAsync();
        var ev = await c.Next(m => m.GetProperty("type").GetString() == "event");
        Assert.Equal("calendar.changed", ev.GetProperty("name").GetString());
        Assert.Equal("b", ev.GetProperty("data").GetProperty("next").GetProperty("title").GetString());

        var next = await c.Ask("calendar.next");
        Assert.Equal("https://zoom.us/j/9", next.GetProperty("data").GetProperty("event").GetProperty("joinUrl").GetString());
        var range = await c.Ask("calendar.range", """{"from":"2026-12-10T00:00:00Z","to":"2026-12-11T00:00:00Z"}""");
        Assert.Equal(1, range.GetProperty("data").GetProperty("events").GetArrayLength());
        var bad = await c.Ask("calendar.addIcs", """{"url":"http://example.com/c.ics"}""");
        Assert.Equal("bad_request", bad.GetProperty("error").GetString());
        var added = await c.Ask("calendar.add", """{"title":"Lunch","start":"2026-12-10T08:30:00Z","end":"2026-12-10T09:00:00Z"}""");
        var localId = added.GetProperty("data").GetProperty("event").GetProperty("id").GetString();
        Assert.Equal("Lunch", (await c.Ask("calendar.next")).GetProperty("data").GetProperty("event").GetProperty("title").GetString());
        Assert.True((await c.Ask("calendar.remove", $$"""{"id":"{{localId}}"}""")).GetProperty("ok").GetBoolean());
        var badAdd = await c.Ask("calendar.add", """{"title":"x","start":"2026-12-10T09:00:00Z","end":"2026-12-10T08:00:00Z"}""");
        Assert.Equal("bad_request", badAdd.GetProperty("error").GetString());
        var notSetUp = await c.Ask("calendar.signIn", """{"provider":"microsoft"}""");
        if (!OAuthConfig.Microsoft.Ready) Assert.Equal("not_setup", notSetUp.GetProperty("error").GetString());
    }

    sealed class FakeHttp(Func<HttpRequestMessage, HttpResponseMessage> f) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage r, CancellationToken ct) => Task.FromResult(f(r));
    }

    sealed class FakeProvider : ICalendarProvider
    {
        public Func<IReadOnlyList<CalendarEvent>> Fetch = () => [];
        public Task<IReadOnlyList<CalendarEvent>> FetchAsync(DateTimeOffset from, DateTimeOffset to, CancellationToken ct) =>
            Task.FromResult(Fetch());
    }

    sealed class FakeSecrets : ISecretStore
    {
        readonly Dictionary<string, string> _d = [];
        public string? Read(string target) => _d.GetValueOrDefault(target);
        public void Write(string target, string secret) => _d[target] = secret;
        public void Delete(string target) => _d.Remove(target);
    }
}

public sealed class CredentialStoreTests
{
    [Fact]
    public void RoundTrip_RealCredentialManager()
    {
        if (!OperatingSystem.IsWindows()) return; // the Mac has KeychainStore (MacTests)
        var store = new CredentialStore();
        var target = $"Kaito/test/{Guid.NewGuid():N}";
        var secret = new string('x', 1800) + "é✓";
        try
        {
            Assert.Null(store.Read(target));
            store.Write(target, secret);
            Assert.Equal(secret, store.Read(target));
            store.Write(target, "rotated");
            Assert.Equal("rotated", store.Read(target));
        }
        finally { store.Delete(target); }
        Assert.Null(store.Read(target));
        store.Delete(target); // missing is fine
    }
}

public sealed class LocalCalendarTests : IDisposable
{
    static readonly DateTimeOffset Now = new(2026, 12, 10, 8, 0, 0, TimeSpan.Zero);
    readonly TempDir _dir = new();
    public void Dispose() => _dir.Dispose();

    CalendarService Svc() => new(_dir.File("calendar.json"), FixedClock.Utc8(Now), new NullSecrets(), new HttpClient(), (_, _) => null);

    [Fact]
    public void Local_Add_ShowsInNextAndRange_Persists_Remove()
    {
        using var svc = Svc();
        var changes = 0;
        svc.Changed += () => changes++;
        var e = svc.AddLocal("Dentist", Now.AddHours(2), Now.AddHours(3), false, "https://zoom.us/j/1", "Main St");
        Assert.Equal(("local", "this-pc"), (e.Provider, e.Account));
        Assert.Equal(1, changes);
        Assert.Equal("Dentist", svc.Next()!.Title);
        Assert.Single(svc.Range(Now, Now.AddDays(1)));

        using var reloaded = Svc();
        Assert.Equal(e, reloaded.Next());
        reloaded.RemoveLocal(e.Id);
        Assert.Null(reloaded.Next());
        Assert.Throws<KeyNotFoundException>(() => reloaded.RemoveLocal(e.Id));
    }

    [Fact]
    public void Local_Rejects_BadInput()
    {
        using var svc = Svc();
        Assert.Throws<ArgumentException>(() => svc.AddLocal(" ", Now, Now.AddHours(1), false, null, null));
        Assert.Throws<ArgumentException>(() => svc.AddLocal("x", Now, Now.AddHours(-1), false, null, null));
        Assert.Throws<ArgumentException>(() => svc.AddLocal("x", Now, Now.AddHours(1), false, "http://zoom.us/j/1", null));
        Assert.Throws<ArgumentException>(() => svc.AddLocal(new string('x', 501), Now, Now.AddHours(1), false, null, null));
        Assert.Null(svc.Next());
    }

    sealed class NullSecrets : ISecretStore
    {
        public string? Read(string target) => null;
        public void Write(string target, string secret) { }
        public void Delete(string target) { }
    }
}
