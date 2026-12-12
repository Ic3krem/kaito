using System.Diagnostics;

namespace Kaito.Core.Agents;

public interface IProcessLauncher
{
    IRunningProcess Start(string file, string args);
}

public interface IRunningProcess
{
    bool HasExited { get; }
    Task StopAsync(TimeSpan grace);
    /// <summary>One line to the child's stdin; a child that already exited is ignored.</summary>
    Task SendLineAsync(string line);
}

/// <summary>
/// Starts a hidden child with stdin piped. Closing stdin is the stop signal; the child also exits by itself
/// when kaito-core dies (pipe closes), so no orphan Node keeps running.
/// </summary>
public sealed class ProcessLauncher : IProcessLauncher
{
    public IRunningProcess Start(string file, string args)
    {
        var p = Process.Start(new ProcessStartInfo(file, args)
        {
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardInput = true,
        }) ?? throw new InvalidOperationException($"could not start {file}");
        return new Running(p);
    }

    sealed class Running(Process p) : IRunningProcess
    {
        public bool HasExited => p.HasExited;

        public async Task SendLineAsync(string line)
        {
            try
            {
                await p.StandardInput.WriteLineAsync(line);
                await p.StandardInput.FlushAsync();
            }
            catch (Exception e) when (e is IOException or ObjectDisposedException or InvalidOperationException) { }
        }

        public async Task StopAsync(TimeSpan grace)
        {
            try { p.StandardInput.Close(); } catch (IOException) { }
            using var cts = new CancellationTokenSource(grace);
            try { await p.WaitForExitAsync(cts.Token); }
            catch (OperationCanceledException) { p.Kill(entireProcessTree: true); await p.WaitForExitAsync(); }
            p.Dispose();
        }
    }
}
