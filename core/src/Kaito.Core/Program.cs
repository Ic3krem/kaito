using Kaito.Core.Agents;
using Kaito.Core.Calendar;
using Kaito.Core.Protocol;
using Kaito.Core.Settings;
using Kaito.Core.Tasks;

namespace Kaito.Core;

public static class Program
{
    public const int ExitAlreadyRunning = 3;

    public static async Task<int> Main(string[] args)
    {
        if (!SingleInstance.TryAcquire(out var instance)) return ExitAlreadyRunning;
        using var held = instance;
        if (OperatingSystem.IsMacOS()) await MacEnvironment.PrepareAsync();
        ISecretStore secrets = OperatingSystem.IsMacOS() ? new KeychainStore() : new CredentialStore();

        var settings = new SettingsStore(CorePaths.SettingsFile);
        var tasks = new TaskStore(CorePaths.TasksFile, TimeProvider.System);
        using var http = new HttpClient { Timeout = TimeSpan.FromSeconds(30), MaxResponseContentBufferSize = 8 * 1024 * 1024 };
        using var calendar = new CalendarService(CorePaths.CalendarFile, TimeProvider.System, secrets, http);
        var keys = new KeyStore(secrets);
        await using var server = new CoreServer(settings, tasks, calendar, keys, CorePaths.CoreJson);
        // continuations run elsewhere: the server's own thread asks for the quit that stops the server
        var quit = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        server.QuitAsked = () => quit.TrySetResult();
        server.Start();
        calendar.Start();

        // --agents <path/to/index.js> for dev runs; installed builds ship agents\index.js beside the exe.
        var i = Array.IndexOf(args, "--agents");
        var entry = i >= 0 && i + 1 < args.Length ? args[i + 1] : Path.Combine(AppContext.BaseDirectory, "agents", "index.js");
        var agents = new AgentsSupervisor(new ProcessLauncher(), "node", entry, keys);
        server.NodeMissing = () => settings.AiEnabled && agents.LastError is not null;
        settings.AiChanged += on => _ = agents.ApplyAsync(settings.AiEnabled); // re-read: events may arrive out of order
        await agents.ApplyAsync(settings.AiEnabled);

        // ponytail: console Ctrl+C / process exit only; the installer plan adds sign-out shutdown for the hidden build.
        Console.CancelKeyPress += (_, e) => { e.Cancel = true; quit.TrySetResult(); };
        AppDomain.CurrentDomain.ProcessExit += (_, _) => quit.TrySetResult();
        Console.WriteLine($"kaito-core {CoreServer.Version} on 127.0.0.1:{server.LocalEndpoint.Port}");
        await quit.Task;
        await agents.ApplyAsync(false);
        return 0;
    }
}
