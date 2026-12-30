using System.Net.NetworkInformation;
using Kaito.Core.Storage;

namespace Kaito.Core.Calendar;

public sealed record CalendarAccount(string Provider, string Account, string Status, List<CalendarEvent> Events);

/// <summary>Local = events added in Kaito itself (provider "local", account "this-pc"); null in files from before it existed.</summary>
public sealed record CalendarFileData(int Version, List<CalendarAccount> Accounts, List<CalendarEvent>? Local = null);

/// <summary>
/// Signed-in calendars merged into one cache (calendar.json: accounts, status and last good events, no secrets).
/// A failed refresh keeps the last good events and only changes the account's status, so an outage never reads as a free day.
/// </summary>
public sealed class CalendarService : IDisposable
{
    public const string Ok = "ok", Syncing = "syncing", SignInNeeded = "signin_needed", Failed = "error";
    static readonly TimeSpan SignInTimeout = TimeSpan.FromMinutes(5);
    static readonly TimeSpan NetworkSettle = TimeSpan.FromSeconds(5);
    /// <summary>What the notch's month grid can page to. ponytail: later days read as free; fetch by month if anyone plans further.</summary>
    const int DaysBack = 31, DaysAhead = 100;
    const int MaxIcsUrl = 2000, MaxTitle = 500, MaxText = 2000;
    static readonly TimeSpan MaxLocalLength = TimeSpan.FromDays(31);

    readonly string _path;
    readonly TimeProvider _clock;
    readonly ISecretStore _secrets;
    readonly HttpClient _http;
    readonly Func<string, string, ICalendarProvider?> _make;
    readonly Lock _gate = new();
    readonly Dictionary<string, ICalendarProvider> _providers = [];
    readonly Dictionary<string, ITimer> _timers = [];
    readonly HashSet<string> _inflight = [];
    readonly CancellationTokenSource _stop = new();
    CalendarFileData _data;
    ITimer? _network;

    public CalendarService(string path, TimeProvider clock, ISecretStore secrets, HttpClient http,
        Func<string, string, ICalendarProvider?>? make = null)
    {
        _path = path;
        _clock = clock;
        _secrets = secrets;
        _http = http;
        _make = make ?? DefaultProvider;
        _data = JsonFile.Read(path, KaitoJson.Default.CalendarFileData, () => new CalendarFileData(1, []));
    }

    public event Action? Changed;

    public static bool ProviderReady(string provider) => provider == "ics" || OAuthConfig.For(provider)?.Ready == true;

    /// <summary>Starts the refresh timers (Graph/Google 5 min, ICS 15 min) and refreshes after network changes.</summary>
    public void Start()
    {
        lock (_gate)
        {
            // Wake from sleep lands here too: Windows reconnects the network after a resume.
            _network = _clock.CreateTimer(_ => _ = RefreshAllAsync(), null, Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
            foreach (var a in _data.Accounts) Schedule(a.Provider, a.Account);
        }
        NetworkChange.NetworkAddressChanged += OnNetworkChanged;
        _ = RefreshAllAsync();
    }

    public void Dispose()
    {
        NetworkChange.NetworkAddressChanged -= OnNetworkChanged;
        _stop.Cancel();
        lock (_gate)
        {
            _network?.Dispose();
            foreach (var t in _timers.Values) t.Dispose();
            _timers.Clear();
        }
    }

    public IReadOnlyList<CalendarAccount> Accounts() { lock (_gate) return [.. _data.Accounts]; }

    public IReadOnlyList<CalendarEvent> Range(DateTimeOffset from, DateTimeOffset to)
    {
        lock (_gate)
            return [.. AllEvents().Where(e => e.Start < to && (e.End > from || e.Start >= from)).OrderBy(e => e.Start)];
    }

    public CalendarEvent? Next()
    {
        lock (_gate) return PickNext(AllEvents(), _clock.GetUtcNow());
    }

    IEnumerable<CalendarEvent> AllEvents() => _data.Accounts.SelectMany(a => a.Events).Concat(_data.Local ?? []); // under _gate

    /// <summary>An event kept only on this PC. ponytail: one-off events only; repeats come with the menu's event editor if asked.</summary>
    public CalendarEvent AddLocal(string title, DateTimeOffset start, DateTimeOffset end, bool allDay, string? joinUrl, string? location)
    {
        if (string.IsNullOrWhiteSpace(title) || title.Length > MaxTitle) throw new ArgumentException("title", nameof(title));
        if (end < start || end - start > MaxLocalLength) throw new ArgumentException("end", nameof(end));
        if (location?.Length > MaxText || joinUrl?.Length > MaxText) throw new ArgumentException("too long");
        var join = CalendarEvent.Blank(joinUrl) is { } j ? CalendarEvent.SafeJoin(j) ?? throw new ArgumentException("https only", nameof(joinUrl)) : null;
        var e = new CalendarEvent($"local-{Guid.NewGuid():N}", "local", "this-pc", title.Trim(),
            start.ToUniversalTime(), end.ToUniversalTime(), allDay, join, CalendarEvent.Blank(location));
        lock (_gate) Save(_data with { Local = [.. _data.Local ?? [], e] });
        Changed?.Invoke();
        return e;
    }

    public void RemoveLocal(string id)
    {
        lock (_gate)
        {
            var local = _data.Local ?? [];
            if (!local.Exists(e => e.Id == id)) throw new KeyNotFoundException(id);
            Save(_data with { Local = [.. local.Where(e => e.Id != id)] });
        }
        Changed?.Invoke();
    }

    /// <summary>The next timed event that has not ended (an ongoing one wins), across every account.</summary>
    public static CalendarEvent? PickNext(IEnumerable<CalendarEvent> events, DateTimeOffset now) =>
        events.Where(e => !e.AllDay && e.End > now).MinBy(e => e.Start);

    public string AddIcs(string url)
    {
        if (url.Length > MaxIcsUrl || !Uri.TryCreate(url, UriKind.Absolute, out var u) || u.Scheme != Uri.UriSchemeHttps)
            throw new ArgumentException("an https address is required", nameof(url));
        var account = IcsProvider.AccountFor(u);
        _secrets.Write(IcsProvider.Target(account), u.AbsoluteUri);
        _ = AddAccount("ics", account);
        return account;
    }

    public async Task<string> SignInAsync(string provider, CancellationToken ct)
    {
        var cfg = OAuthConfig.For(provider) ?? throw new ArgumentException("unknown provider", nameof(provider));
        if (!cfg.Ready) throw new OAuthException("not_setup");
        using var cts = CancellationTokenSource.CreateLinkedTokenSource(ct, _stop.Token);
        cts.CancelAfter(SignInTimeout);
        var (account, refresh) = await OAuthLoopback.SignInAsync(cfg, _http, cts.Token);
        _secrets.Write(OAuthAccount.Target(provider, account), refresh);
        lock (_gate) _providers.Remove(Key(provider, account)); // forget an access token from an earlier sign-in
        await AddAccount(provider, account);
        return account;
    }

    public void SignOut(string provider, string account)
    {
        var key = Key(provider, account);
        lock (_gate)
        {
            if (Find(key) is null) throw new KeyNotFoundException(key);
            Save(_data with { Accounts = [.. _data.Accounts.Where(a => Key(a.Provider, a.Account) != key)] });
            if (_timers.Remove(key, out var t)) t.Dispose();
            _providers.Remove(key);
        }
        _secrets.Delete(provider == "ics" ? IcsProvider.Target(account) : OAuthAccount.Target(provider, account));
        Changed?.Invoke();
    }

    public Task AddAccount(string provider, string account)
    {
        lock (_gate)
        {
            if (Find(Key(provider, account)) is null)
                Save(_data with { Accounts = [.. _data.Accounts, new CalendarAccount(provider, account, Syncing, [])] });
            Schedule(provider, account);
        }
        Changed?.Invoke();
        return Refresh(provider, account);
    }

    public Task RefreshAllAsync()
    {
        List<CalendarAccount> all;
        lock (_gate) all = [.. _data.Accounts];
        return Task.WhenAll(all.Select(a => Refresh(a.Provider, a.Account)));
    }

    async Task Refresh(string provider, string account)
    {
        var key = Key(provider, account);
        ICalendarProvider? p;
        lock (_gate)
        {
            if (Find(key) is null || !_inflight.Add(key)) return;
            if (!_providers.TryGetValue(key, out p) && (p = _make(provider, account)) is not null) _providers[key] = p;
        }
        try
        {
            string status;
            List<CalendarEvent>? events = null;
            try
            {
                if (p is null) throw new InvalidOperationException($"no provider {provider}");
                var now = _clock.GetLocalNow();
                var today = new DateTimeOffset(now.Date, now.Offset);
                events = [.. (await p.FetchAsync(today.AddDays(-DaysBack), today.AddDays(DaysAhead), _stop.Token)).OrderBy(e => e.Start)];
                status = Ok;
            }
            catch (SignInNeededException) { status = SignInNeeded; }
            catch (OperationCanceledException) when (_stop.IsCancellationRequested) { return; }
            catch (Exception) { status = Failed; } // offline, HTTP error, bad feed: the last good events stay
            Update(key, status, events);
        }
        finally { lock (_gate) _inflight.Remove(key); }
    }

    void Update(string key, string status, List<CalendarEvent>? events)
    {
        lock (_gate)
        {
            var i = _data.Accounts.FindIndex(a => Key(a.Provider, a.Account) == key);
            if (i < 0) return; // signed out while fetching
            var old = _data.Accounts[i];
            var next = old with { Status = status, Events = events ?? old.Events };
            if (next.Status == old.Status && next.Events.SequenceEqual(old.Events)) return;
            Save(_data with { Accounts = new List<CalendarAccount>(_data.Accounts) { [i] = next } });
        }
        Changed?.Invoke();
    }

    void Schedule(string provider, string account) // under _gate; timers only once started
    {
        var key = Key(provider, account);
        if (_network is null || _timers.ContainsKey(key)) return;
        var every = provider == "ics" ? TimeSpan.FromMinutes(15) : TimeSpan.FromMinutes(5);
        _timers[key] = _clock.CreateTimer(_ => _ = Refresh(provider, account), null, every, every);
    }

    void OnNetworkChanged(object? sender, EventArgs e)
    {
        lock (_gate) _network?.Change(NetworkSettle, Timeout.InfiniteTimeSpan); // one refresh after the burst settles
    }

    ICalendarProvider? DefaultProvider(string provider, string account) => provider switch
    {
        "ics" => new IcsProvider(_http, _secrets, account),
        "microsoft" => new GraphProvider(new OAuthAccount(OAuthConfig.Microsoft, account, _secrets, _http, _clock)),
        "google" => new GoogleProvider(new OAuthAccount(OAuthConfig.Google, account, _secrets, _http, _clock)),
        _ => null,
    };

    CalendarAccount? Find(string key) => _data.Accounts.Find(a => Key(a.Provider, a.Account) == key);

    static string Key(string provider, string account) => $"{provider}/{account}";

    void Save(CalendarFileData next)
    {
        JsonFile.Write(_path, next, KaitoJson.Default.CalendarFileData);
        _data = next; // only after the write succeeded
    }
}
