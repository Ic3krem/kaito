using System.Globalization;
using System.Text.Json;

namespace Kaito.Core.Calendar;

/// <summary>Microsoft 365 / Outlook.com via Microsoft Graph calendarView (recurrences already expanded), times in UTC.</summary>
public sealed class GraphProvider(OAuthAccount auth) : ICalendarProvider
{
    const int MaxPages = 20;

    public async Task<IReadOnlyList<CalendarEvent>> FetchAsync(DateTimeOffset from, DateTimeOffset to, CancellationToken ct)
    {
        var url = "https://graph.microsoft.com/v1.0/me/calendarView" +
                  $"?startDateTime={Iso(from)}&endDateTime={Iso(to)}&$top=100" +
                  "&$select=subject,start,end,isAllDay,isCancelled,onlineMeeting,location";
        var events = new List<CalendarEvent>();
        for (var page = 0; url is not null && page < MaxPages; page++)
        {
            using var doc = await auth.GetJsonAsync(url, ct, prefer: "outlook.timezone=\"UTC\"");
            var root = doc.RootElement;
            foreach (var e in root.GetProperty("value").EnumerateArray())
            {
                if (Bool(e, "isCancelled")) continue;
                events.Add(new CalendarEvent(
                    Str(e, "id") ?? "", "microsoft", auth.Account,
                    CalendarEvent.Blank(Str(e, "subject")) ?? CalendarEvent.NoTitle,
                    Time(e.GetProperty("start")), Time(e.GetProperty("end")), Bool(e, "isAllDay"),
                    CalendarEvent.SafeJoin(Obj(e, "onlineMeeting") is { } m ? Str(m, "joinUrl") : null),
                    CalendarEvent.Blank(Obj(e, "location") is { } l ? Str(l, "displayName") : null)));
            }
            url = Str(root, "@odata.nextLink");
        }
        return events;
    }

    static string Iso(DateTimeOffset t) => t.UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture);

    // Prefer: outlook.timezone="UTC" makes dateTime UTC without an offset.
    static DateTimeOffset Time(JsonElement t) => DateTimeOffset.Parse(Str(t, "dateTime") ?? throw new FormatException("dateTime"),
        CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal | DateTimeStyles.AdjustToUniversal);

    internal static string? Str(JsonElement e, string n) =>
        e.TryGetProperty(n, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;

    internal static JsonElement? Obj(JsonElement e, string n) =>
        e.TryGetProperty(n, out var v) && v.ValueKind == JsonValueKind.Object ? v : null;

    static bool Bool(JsonElement e, string n) => e.TryGetProperty(n, out var v) && v.ValueKind == JsonValueKind.True;
}
