namespace Kaito.Core.Agents;

/// <summary>Runs one kaito-agents (Node) process while AI is on, none while it is off.</summary>
public sealed class AgentsSupervisor
{
    static readonly TimeSpan Grace = TimeSpan.FromSeconds(5);
    readonly SemaphoreSlim _gate = new(1, 1);
    readonly IProcessLauncher launcher;
    readonly string nodeExe, entryScript;
    readonly KeyStore? _keys;
    IRunningProcess? _current;

    /// <param name="keys">API keys, written to the child's stdin after start and after every change (never over the WebSocket).</param>
    public AgentsSupervisor(IProcessLauncher launcher, string nodeExe, string entryScript, KeyStore? keys = null)
    {
        this.launcher = launcher;
        this.nodeExe = nodeExe;
        this.entryScript = entryScript;
        _keys = keys;
        if (keys is not null) keys.Changed += () => _ = ResendKeysAsync();
    }

    async Task ResendKeysAsync()
    {
        await _gate.WaitAsync();
        try
        {
            if (_current is { HasExited: false } p) await SendKeys(p);
        }
        finally { _gate.Release(); }
    }

    async Task SendKeys(IRunningProcess p)
    {
        string line;
        try { line = _keys!.SnapshotLine(); }
        catch (IOException) { return; } // Credential Manager refused the read: Node keeps the keys it has
        await p.SendLineAsync(line);
    }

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
                    if (_keys is not null) await SendKeys(_current);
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
