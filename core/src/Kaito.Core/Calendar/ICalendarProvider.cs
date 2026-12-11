namespace Kaito.Core.Calendar;

/// <summary>One signed-in calendar account (or one ICS feed).</summary>
public interface ICalendarProvider
{
    /// <summary>Events overlapping [from, to). Throws <see cref="SignInNeededException"/> when the account must sign in again.</summary>
    Task<IReadOnlyList<CalendarEvent>> FetchAsync(DateTimeOffset from, DateTimeOffset to, CancellationToken ct);
}

public sealed class SignInNeededException() : Exception("signin_needed");
