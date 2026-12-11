namespace Kaito.Core.Calendar;

/// <summary>One meeting, times in UTC. All-day events start at UTC midnight of their date.</summary>
public sealed record CalendarEvent(
    string Id, string Provider, string Account, string Title,
    DateTimeOffset Start, DateTimeOffset End, bool AllDay, string? JoinUrl, string? Location)
{
    public const string NoTitle = "(No title)";

    /// <summary>Only absolute https links are passed on to the island's Join button.</summary>
    public static string? SafeJoin(string? url) =>
        Uri.TryCreate(url, UriKind.Absolute, out var u) && u.Scheme == Uri.UriSchemeHttps ? u.AbsoluteUri : null;

    public static string? Blank(string? s) => string.IsNullOrWhiteSpace(s) ? null : s;
}
