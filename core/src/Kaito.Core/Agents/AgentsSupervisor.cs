namespace Kaito.Core.Agents;

/// <summary>Runs one kaito-agents (Node) process while AI is on, none while it is off.</summary>
public sealed class AgentsSupervisor(IProcessLauncher launcher, string nodeExe, string entryScript)
{
    static readonly TimeSpan Grace = TimeSpan.FromSeconds(5);
    readonly SemaphoreSlim _gate = new(1, 1);
    IRunningProcess? _current;

    public int RunningCount => _current is { HasExited: false } ? 1 : 0;

    /// <summary>Why the last start failed (for example Node not installed); null after a good start.</summary>
    public string? LastError { get; private set; }

    public async Task ApplyAsync(bool aiOn)
    {
        await _gate.WaitAsync();
        try
        {
            if (aiOn)
            {
                if (_current is { HasExited: false }) return;
                try
                {
                    _current = launcher.Start(nodeExe, $"\"{entryScript}\"");
                    LastError = null;
                }
                catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException)
                {
                    _current = null;
                    LastError = e.Message;
                }
            }
            else if (_current is not null)
            {
                if (!_current.HasExited) await _current.StopAsync(Grace);
                _current = null;
            }
        }
        finally { _gate.Release(); }
    }
}
