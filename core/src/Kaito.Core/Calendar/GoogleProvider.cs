using System.Globalization;
using System.Text.Json;
using static Kaito.Core.Calendar.GraphProvider;

namespace Kaito.Core.Calendar;

/// <summary>Google Calendar, primary calendar, recurrences expanded by the API (singleEvents=true).</summary>
public sealed class GoogleProvider(OAuthAccount auth) : ICalendarProvider
{
    const int MaxPages = 20;

    public async Task<IReadOnlyList<CalendarEvent>> FetchAsync(DateTimeOffset from, DateTimeOffset to, CancellationToken ct)
    {
        var baseUrl = "https://www.googleapis.com/calendar/v3/calendars/primary/events?singleEvents=true&orderBy=startTime&maxResults=250" +
                      $"&timeMin={Uri.EscapeDataString(Iso(from))}&timeMax={Uri.EscapeDataString(Iso(to))}";
        var events = new List<CalendarEvent>();
        string? pageToken = null;
        for (var page = 0; page < MaxPages; page++)
        {
            using var doc = await auth.GetJsonAsync(pageToken is null ? baseUrl : $"{baseUrl}&pageToken={Uri.EscapeDataString(pageToken)}", ct);
            var root = doc.RootElement;
            if (root.TryGetProperty("items", out var items))
                foreach (var e in items.EnumerateArray())
                {
                    if (Str(e, "status") == "cancelled" || Obj(e, "start") is not { } s || Obj(e, "end") is not { } en) continue;
                    events.Add(new CalendarEvent(
                        Str(e, "id") ?? "", "google", auth.Account,
                        CalendarEvent.Blank(Str(e, "summary")) ?? CalendarEvent.NoTitle,
                        Time(s), Time(en), Str(s, "date") is not null,
                        CalendarEvent.SafeJoin(Str(e, "hangoutLink") ?? VideoEntry(e)),
                        CalendarEvent.Blank(Str(e, "location"))));
                }
            if ((pageToken = Str(root, "nextPageToken")) is null) break;
        }
        return events;
    }

    static string? VideoEntry(JsonElement e)
    {
        if (Obj(e, "conferenceData") is not { } cd || !cd.TryGetProperty("entryPoints", out var eps) || eps.ValueKind != JsonValueKind.Array)
            return null;
        foreach (var ep in eps.EnumerateArray())
            if (Str(ep, "entryPointType") == "video") return Str(ep, "uri");
        return null;
    }

    static string Iso(DateTimeOffset t) => t.UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture);

    static DateTimeOffset Time(JsonElement t) =>
        Str(t, "dateTime") is { } dt ? DateTimeOffset.Parse(dt, CultureInfo.InvariantCulture).ToUniversalTime()
        : Str(t, "date") is { } d ? new DateTimeOffset(DateTime.ParseExact(d, "yyyy-MM-dd", CultureInfo.InvariantCulture), TimeSpan.Zero)
        : throw new FormatException("start/end");
}
