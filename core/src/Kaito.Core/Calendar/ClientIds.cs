namespace Kaito.Core.Calendar;

/// <summary>
/// Public OAuth client ids (not secrets: desktop apps cannot keep one). Empty = that provider shows "Not set up".
/// Microsoft: Entra app registration, "Accounts in any organizational directory and personal Microsoft accounts",
///   platform "Mobile and desktop applications", redirect URI http://127.0.0.1, allow public client flows,
///   delegated Graph permissions Calendars.Read + offline_access (+ openid, profile).
/// Google: OAuth client of type "Desktop app", scope calendar.readonly. Google requires its "client secret" for
///   installed apps in the token call; Google documents it as not confidential for this client type.
/// </summary>
static class ClientIds
{
    public const string Microsoft = "";
    public const string Google = "";
    public const string GoogleInstalledAppSecret = "";
}
