using System.Globalization;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;

namespace Kaito.Core.Calendar;

/// <summary>A subscribed ICS feed. The URL can hold a private key, so it lives in Credential Manager, not calendar.json.</summary>
public sealed class IcsProvider(HttpClient http, ISecretStore secrets, string account) : ICalendarProvider
{
    public static string Target(string account) => $"Kaito/ics/{account}";

    public static string AccountFor(Uri url) =>
        $"{url.Host}-{Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(url.AbsoluteUri)))[..8]}";

    public async Task<IReadOnlyList<CalendarEvent>> FetchAsync(DateTimeOffset from, DateTimeOffset to, CancellationToken ct)
    {
        var url = secrets.Read(Target(account)) ?? throw new InvalidOperationException("ICS address missing");
        var text = await http.GetStringAsync(url, ct); // HttpClient refuses https -> http redirects
        return IcsParser.Parse(text, account, from, to, TimeZoneInfo.Local);
    }
}

/// <summary>
/// VEVENTs with DTSTART/DTEND/DURATION, TZID, EXDATE, RECURRENCE-ID overrides and RRULE
/// FREQ=DAILY|WEEKLY|MONTHLY with INTERVAL, COUNT, UNTIL and BYDAY (incl. 2TU / -1FR in MONTHLY).
/// </summary>
public static partial class IcsParser
{
    const int MaxPeriods = 20_000; // a daily rule started ~55 years ago still reaches today

    sealed record Prop(string Name, Dictionary<string, string> Params, string Value);
    readonly record struct Stamp(DateTime Wall, TimeZoneInfo? Zone, bool Utc, bool IsDate);

    public static List<CalendarEvent> Parse(string text, string account, DateTimeOffset from, DateTimeOffset to, TimeZoneInfo local)
    {
        var events = ReadEvents(text);
        var overridden = new HashSet<(string, DateTime)>(); // instances moved or cancelled by a RECURRENCE-ID entry
        foreach (var e in events)
            if (One(e, "RECURRENCE-ID") is { } rid && TryStamp(rid, rid.Value, local) is { } s)
                overridden.Add((One(e, "UID")?.Value ?? "", ToUtc(s, s.Wall)));

        var result = new List<CalendarEvent>();
        foreach (var e in events)
        {
            try { Expand(e, account, from.UtcDateTime, to.UtcDateTime, local, overridden, result); }
            catch (Exception ex) when (ex is FormatException or ArgumentException) { } // one bad event never hides the rest
        }
        result.Sort((a, b) => a.Start.CompareTo(b.Start));
        return result;
    }

    static void Expand(Dictionary<string, List<Prop>> e, string account, DateTime from, DateTime to, TimeZoneInfo local,
        HashSet<(string, DateTime)> overridden, List<CalendarEvent> result)
    {
        if (One(e, "STATUS")?.Value.Equals("CANCELLED", StringComparison.OrdinalIgnoreCase) == true) return;
        if (One(e, "DTSTART") is not { } dtstart) return;
        var start = ParseStamp(dtstart, dtstart.Value, local);
        var startUtc = ToUtc(start, start.Wall);
        var dur = One(e, "DTEND") is { } de ? ToUtc(ParseStamp(de, de.Value, local)) - startUtc
            : One(e, "DURATION") is { } du ? Duration(du.Value)
            : start.IsDate ? TimeSpan.FromDays(1) : TimeSpan.Zero;
        if (dur < TimeSpan.Zero) dur = TimeSpan.Zero;

        var uid = One(e, "UID")?.Value ?? "";
        var title = CalendarEvent.Blank(Unescape(One(e, "SUMMARY")?.Value)) ?? CalendarEvent.NoTitle;
        var location = CalendarEvent.Blank(Unescape(One(e, "LOCATION")?.Value));
        var join = CalendarEvent.SafeJoin((One(e, "URL") ?? One(e, "X-GOOGLE-CONFERENCE") ?? One(e, "X-MICROSOFT-SKYPETEAMSMEETINGURL"))?.Value);
        var exdates = new HashSet<DateTime>();
        foreach (var p in e.GetValueOrDefault("EXDATE") ?? [])
            foreach (var v in p.Value.Split(','))
                exdates.Add(ToUtc(ParseStamp(p, v, local)));
        var isOverride = e.ContainsKey("RECURRENCE-ID");

        foreach (var wall in Occurrences(start, isOverride ? null : One(e, "RRULE")?.Value))
        {
            var s = ToUtc(start, wall);
            if (s >= to) break;
            if (s + dur <= from && s < from) continue;
            if (exdates.Contains(s) || (!isOverride && overridden.Contains((uid, s)))) continue;
            result.Add(new CalendarEvent($"{uid}/{s:yyyyMMdd'T'HHmmss'Z'}", "ics", account, title,
                new DateTimeOffset(s), new DateTimeOffset(s + dur), start.IsDate, join, location));
        }
    }

    static IEnumerable<DateTime> Occurrences(Stamp start, string? rrule)
    {
        yield return start.Wall; // DTSTART is always the first instance
        if (rrule is null) yield break;
        var r = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var kv in rrule.Split(';'))
            if (kv.Split('=', 2) is [var k, var v]) r[k] = v;
        var freq = r.GetValueOrDefault("FREQ")?.ToUpperInvariant();
        // ponytail: YEARLY, BYMONTHDAY, BYSETPOS and BYMONTH are not expanded (first instance only); add when a real feed needs them.
        if (freq is not ("DAILY" or "WEEKLY" or "MONTHLY")) yield break;
        var interval = int.TryParse(r.GetValueOrDefault("INTERVAL"), out var iv) && iv > 0 ? iv : 1;
        int? count = int.TryParse(r.GetValueOrDefault("COUNT"), out var c) ? c : null;
        DateTime? untilUtc = null, untilWall = null;
        if (r.GetValueOrDefault("UNTIL") is { } u)
        {
            var date = u.Length == 8;
            var t = DateTime.ParseExact(u.TrimEnd('Z'), date ? "yyyyMMdd" : "yyyyMMdd'T'HHmmss", CultureInfo.InvariantCulture);
            if (u.EndsWith('Z')) untilUtc = t;
            else untilWall = date ? t.AddDays(1).AddTicks(-1) : t;
        }
        var byDay = ParseByDay(r.GetValueOrDefault("BYDAY"));
        var emitted = 1;
        for (var p = 1; p < MaxPeriods; p++)
            foreach (var w in Period(freq, start.Wall, (p - 1) * interval, byDay))
            {
                if (w <= start.Wall) continue;
                if ((untilUtc is { } uu && ToUtc(start, w) > uu) || (untilWall is { } uw && w > uw)) yield break;
                if (count is { } n && emitted >= n) yield break;
                emitted++;
                yield return w;
            }
    }

    /// <summary>Wall-clock candidates of the n-th period after DTSTART's, ascending.</summary>
    static IEnumerable<DateTime> Period(string freq, DateTime s, int n, List<(int Ord, DayOfWeek Day)> byDay)
    {
        var time = s.TimeOfDay;
        if (freq == "DAILY")
        {
            var d = s.Date.AddDays(n);
            if (byDay.Count == 0 || byDay.Any(b => b.Day == d.DayOfWeek)) yield return d + time;
        }
        else if (freq == "WEEKLY")
        {
            var monday = s.Date.AddDays(-(((int)s.DayOfWeek + 6) % 7) + 7L * n);
            IEnumerable<DayOfWeek> days = byDay.Count == 0 ? [s.DayOfWeek] : byDay.Select(b => b.Day);
            foreach (var off in days.Select(x => ((int)x + 6) % 7).Distinct().Order()) yield return monday.AddDays(off) + time;
        }
        else
        {
            var first = new DateTime(s.Year, s.Month, 1).AddMonths(n);
            var len = DateTime.DaysInMonth(first.Year, first.Month);
            if (byDay.Count == 0)
            {
                if (s.Day <= len) yield return first.AddDays(s.Day - 1) + time; // RFC 5545: months without that day are skipped
                yield break;
            }
            var hits = new SortedSet<int>();
            foreach (var (ord, day) in byDay)
            {
                var firstHit = ((int)day - (int)first.DayOfWeek + 7) % 7;
                var all = Enumerable.Range(0, 5).Select(k => firstHit + 7 * k).Where(x => x < len).ToList();
                if (ord == 0) hits.UnionWith(all);
                else if (ord > 0 && ord <= all.Count) hits.Add(all[ord - 1]);
                else if (ord < 0 && -ord <= all.Count) hits.Add(all[all.Count + ord]);
            }
            foreach (var h in hits) yield return first.AddDays(h) + time;
        }
    }

    static List<(int, DayOfWeek)> ParseByDay(string? s)
    {
        var list = new List<(int, DayOfWeek)>();
        foreach (var part in s?.Split(',') ?? [])
        {
            if (part.Length < 2) continue;
            DayOfWeek? day = part[^2..].ToUpperInvariant() switch
            {
                "MO" => DayOfWeek.Monday, "TU" => DayOfWeek.Tuesday, "WE" => DayOfWeek.Wednesday, "TH" => DayOfWeek.Thursday,
                "FR" => DayOfWeek.Friday, "SA" => DayOfWeek.Saturday, "SU" => DayOfWeek.Sunday, _ => null,
            };
            if (day is { } d) list.Add((part.Length > 2 && int.TryParse(part[..^2], out var o) ? o : 0, d));
        }
        return list;
    }

    static Stamp ParseStamp(Prop p, string value, TimeZoneInfo local)
    {
        value = value.Trim();
        var isDate = value.Length == 8 || string.Equals(p.Params.GetValueOrDefault("VALUE"), "DATE", StringComparison.OrdinalIgnoreCase);
        var utc = value.EndsWith('Z');
        var wall = DateTime.ParseExact(utc ? value[..^1] : value, isDate ? "yyyyMMdd" : "yyyyMMdd'T'HHmmss", CultureInfo.InvariantCulture);
        // ponytail: an unknown TZID is read as local time rather than dropped; VTIMEZONE blocks are not parsed.
        var zone = utc || isDate ? null : p.Params.TryGetValue("TZID", out var tz) ? TimeZones.Find(tz) ?? local : local;
        return new Stamp(wall, zone, utc, isDate);
    }

    static Stamp? TryStamp(Prop p, string value, TimeZoneInfo local)
    {
        try { return ParseStamp(p, value, local); } catch (FormatException) { return null; }
    }

    static DateTime ToUtc(Stamp s) => ToUtc(s, s.Wall);

    static DateTime ToUtc(Stamp s, DateTime wall)
    {
        if (s.Utc || s.IsDate) return DateTime.SpecifyKind(wall, DateTimeKind.Utc);
        wall = DateTime.SpecifyKind(wall, DateTimeKind.Unspecified);
        if (s.Zone!.IsInvalidTime(wall)) wall = wall.AddHours(1); // inside the spring-forward gap
        return TimeZoneInfo.ConvertTimeToUtc(wall, s.Zone);
    }

    static TimeSpan Duration(string v)
    {
        var m = DurationRx().Match(v.Trim());
        if (!m.Success) throw new FormatException("DURATION");
        int G(string g) => m.Groups[g].Success ? int.Parse(m.Groups[g].Value, CultureInfo.InvariantCulture) : 0;
        var t = new TimeSpan(G("w") * 7 + G("d"), G("h"), G("m"), G("s"));
        return m.Groups["neg"].Success ? -t : t;
    }

    [GeneratedRegex(@"^(?<neg>-)?\+?P(?:(?<w>\d+)W)?(?:(?<d>\d+)D)?(?:T(?:(?<h>\d+)H)?(?:(?<m>\d+)M)?(?:(?<s>\d+)S)?)?$")]
    private static partial Regex DurationRx();

    static string? Unescape(string? s)
    {
        if (s is null || !s.Contains('\\')) return s;
        var b = new StringBuilder(s.Length);
        for (var i = 0; i < s.Length; i++)
        {
            if (s[i] == '\\' && i + 1 < s.Length)
            {
                var n = s[++i];
                b.Append(n is 'n' or 'N' ? '\n' : n);
            }
            else b.Append(s[i]);
        }
        return b.ToString();
    }

    static Prop? One(Dictionary<string, List<Prop>> e, string name) => e.TryGetValue(name, out var l) ? l[0] : null;

    static List<Dictionary<string, List<Prop>>> ReadEvents(string text)
    {
        var lines = text.Replace("\r\n", "\n").Replace("\n ", "").Replace("\n\t", "").Split('\n');
        var list = new List<Dictionary<string, List<Prop>>>();
        Dictionary<string, List<Prop>>? cur = null;
        var depth = 0; // VALARM and other blocks nested in a VEVENT
        foreach (var raw in lines)
        {
            var line = raw.TrimEnd('\r');
            if (line.Equals("BEGIN:VEVENT", StringComparison.OrdinalIgnoreCase)) { cur = new(StringComparer.OrdinalIgnoreCase); depth = 0; continue; }
            if (cur is null || line.Length == 0) continue;
            if (line.Equals("END:VEVENT", StringComparison.OrdinalIgnoreCase)) { list.Add(cur); cur = null; continue; }
            if (line.StartsWith("BEGIN:", StringComparison.OrdinalIgnoreCase)) { depth++; continue; }
            if (line.StartsWith("END:", StringComparison.OrdinalIgnoreCase)) { depth--; continue; }
            if (depth > 0 || ParseLine(line) is not { } p) continue;
            if (!cur.TryGetValue(p.Name, out var l)) cur[p.Name] = l = [];
            l.Add(p);
        }
        return list;
    }

    static Prop? ParseLine(string line)
    {
        var quoted = false;
        var colon = -1;
        for (var i = 0; i < line.Length && colon < 0; i++)
            if (line[i] == '"') quoted = !quoted;
            else if (line[i] == ':' && !quoted) colon = i;
        if (colon <= 0) return null;
        var head = line[..colon].Split(';');
        var ps = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var h in head.AsSpan(1))
            if (h.IndexOf('=') is var eq and > 0) ps[h[..eq]] = h[(eq + 1)..].Trim('"');
        return new Prop(head[0].ToUpperInvariant(), ps, line[(colon + 1)..]);
    }
}

static partial class TimeZones
{
    public static TimeZoneInfo? Find(string tzid)
    {
        tzid = tzid.Trim().Trim('"').TrimStart('/');
        return TryFind(tzid) ?? ((OperatingSystem.IsMacOS() ? IanaId(tzid) : WindowsId(tzid)) is { } id ? TryFind(id) : null);
    }

    static TimeZoneInfo? TryFind(string id)
    {
        try { return TimeZoneInfo.FindSystemTimeZoneById(id); }
        catch (Exception e) when (e is TimeZoneNotFoundException or InvalidTimeZoneException) { return null; }
    }

    // InvariantGlobalization switches off .NET's IANA mapping; Windows 10 1903+ ships ICU as icu.dll with the same CLDR table.
    static string? WindowsId(string iana)
    {
        try
        {
            var buf = new char[128];
            var status = 0;
            var n = ucal_getWindowsTimeZoneID(iana, iana.Length, buf, buf.Length, ref status);
            return status <= 0 && n > 0 ? new string(buf, 0, n) : null;
        }
        // ponytail: Windows 10 1809 has no icu.dll, so IANA TZIDs fall back to local time there.
        catch (Exception e) when (e is DllNotFoundException or EntryPointNotFoundException) { return null; }
    }

    // The other way round on the Mac: it knows IANA names, and Outlook calendars carry Windows ones.
    static string? IanaId(string windows)
    {
        var buf = new char[128];
        var status = 0;
        var n = ucal_getTimeZoneIDForWindowsID(windows, windows.Length, null, buf, buf.Length, ref status);
        return status <= 0 && n > 0 ? new string(buf, 0, n) : null;
    }

    [LibraryImport("/usr/lib/libicucore.dylib", StringMarshalling = StringMarshalling.Utf16)]
    private static partial int ucal_getTimeZoneIDForWindowsID(string winid, int len, [MarshalAs(UnmanagedType.LPStr)] string? region, [Out] char[] id, int cap, ref int status);

    [LibraryImport("icu.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial int ucal_getWindowsTimeZoneID(string id, int len, [Out] char[] winid, int cap, ref int status);
}
