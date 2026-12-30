using System.Diagnostics;

namespace Kaito.Core;

/// <summary>Mac apps do not get the Terminal's PATH, so node, claude and codex would not be found.</summary>
public static class MacEnvironment
{
    const string Mark = "__kaito_path__";

    /// <summary>Sets PATH as the user's own shell has it, and APPDATA (what kaito-agents reads) for every child.</summary>
    public static async Task PrepareAsync()
    {
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        Environment.SetEnvironmentVariable("PATH", Merge(await FromShell(), Environment.GetEnvironmentVariable("PATH"), home));
        Environment.SetEnvironmentVariable("APPDATA", Path.GetDirectoryName(CorePaths.DataDir));
    }

    /// <summary>The shell's folders first, then ours, then the usual places; each once.</summary>
    public static string Merge(string? shell, string? own, string home) =>
        string.Join(':', $"{shell}:{own}:/opt/homebrew/bin:/usr/local/bin:{home}/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
            .Split(':', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).Distinct());

    /// <summary>Start-up files may print anything, so the answer sits between two marks.</summary>
    public static string? Between(string output) => output.Split(Mark) is { Length: >= 3 } p ? p[^2].Trim() : null;

    static async Task<string?> FromShell()
    {
        var shell = Environment.GetEnvironmentVariable("SHELL") is { Length: > 0 } s ? s : "/bin/zsh";
        try
        {
            var info = new ProcessStartInfo(shell) { RedirectStandardOutput = true, RedirectStandardError = true, RedirectStandardInput = true };
            // printenv and not $PATH: fish prints its list with spaces
            foreach (var a in new[] { "-i", "-l", "-c", $"echo {Mark}; /usr/bin/printenv PATH; echo {Mark}" }) info.ArgumentList.Add(a);
            using var p = Process.Start(info);
            if (p is null) return null;
            p.StandardInput.Close();
            _ = p.StandardError.ReadToEndAsync();
            using var limit = new CancellationTokenSource(TimeSpan.FromSeconds(5));
            try { return Between(await p.StandardOutput.ReadToEndAsync(limit.Token)); }
            catch (OperationCanceledException) { p.Kill(entireProcessTree: true); return null; } // a start-up file that waits for something
        }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or IOException or InvalidOperationException) { return null; }
    }
}
