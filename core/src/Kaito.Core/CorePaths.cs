namespace Kaito.Core;

/// <summary>Where kaito-core keeps its files: %APPDATA%\Kaito, or a test root.</summary>
public static class CorePaths
{
    // %APPDATA% first: the notch reads the same variable, so both sides always agree.
    public static string DataDir { get; private set; } = Path.Combine(
        Environment.GetEnvironmentVariable("APPDATA") is { Length: > 0 } appData
            ? appData
            : Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "Kaito");

    public static string CoreJson => Path.Combine(DataDir, "core.json");
    public static string SettingsFile => Path.Combine(DataDir, "settings.json");
    public static string CalendarFile => Path.Combine(DataDir, "calendar.json");
    public static string TasksFile => Path.Combine(DataDir, "tasks.json");

    public static void UseRoot(string dir) => DataDir = dir;
}
