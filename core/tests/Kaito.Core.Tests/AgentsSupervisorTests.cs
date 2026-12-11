using Kaito.Core.Agents;

namespace Kaito.Core.Tests;

public class AgentsSupervisorTests
{
    sealed class FakeLauncher : IProcessLauncher
    {
        int _alive;
        public int Started, MaxAlive;
        public bool Fail;
        public FakeProcess? Last;

        public IRunningProcess Start(string file, string args)
        {
            if (Fail) throw new System.ComponentModel.Win32Exception(2);
            Started++;
            MaxAlive = Math.Max(MaxAlive, Interlocked.Increment(ref _alive));
            return Last = new FakeProcess(this);
        }

        public sealed class FakeProcess(FakeLauncher owner) : IRunningProcess
        {
            public bool HasExited { get; private set; }

            public async Task StopAsync(TimeSpan grace)
            {
                await Task.Yield();
                Crash();
            }

            public void Crash()
            {
                if (HasExited) return;
                HasExited = true;
                Interlocked.Decrement(ref owner._alive);
            }
        }
    }

    static AgentsSupervisor Make(FakeLauncher l) => new(l, "node", "agents/index.js");

    [Fact]
    public async Task AiOffAtStart_StartsNothing()
    {
        var l = new FakeLauncher();
        var s = Make(l);
        await s.ApplyAsync(false);
        Assert.Equal(0, l.Started);
        Assert.Equal(0, s.RunningCount);
    }

    [Fact]
    public async Task TurnOn_StartsExactlyOne()
    {
        var l = new FakeLauncher();
        var s = Make(l);
        await s.ApplyAsync(true);
        Assert.Equal(1, l.Started);
        Assert.Equal(1, s.RunningCount);
    }

    [Fact]
    public async Task TurnOnTwice_StillOne()
    {
        var l = new FakeLauncher();
        var s = Make(l);
        await s.ApplyAsync(true);
        await s.ApplyAsync(true);
        Assert.Equal(1, l.Started);
    }

    [Fact]
    public async Task TurnOff_StopsIt()
    {
        var l = new FakeLauncher();
        var s = Make(l);
        await s.ApplyAsync(true);
        await s.ApplyAsync(false);
        Assert.True(l.Last!.HasExited);
        Assert.Equal(0, s.RunningCount);
    }

    [Fact]
    public async Task RapidToggle_LeavesAtMostOneProcess()
    {
        var l = new FakeLauncher();
        var s = Make(l);
        await Task.WhenAll(Enumerable.Range(0, 20).Select(i => Task.Run(() => s.ApplyAsync(i % 2 == 0))));
        await s.ApplyAsync(false);
        Assert.Equal(0, s.RunningCount);
        Assert.True(l.MaxAlive <= 1);
    }

    [Fact]
    public async Task CrashedProcess_RestartedOnNextApplyTrue()
    {
        var l = new FakeLauncher();
        var s = Make(l);
        await s.ApplyAsync(true);
        l.Last!.Crash();
        Assert.Equal(0, s.RunningCount);
        await s.ApplyAsync(true);
        Assert.Equal(2, l.Started);
        Assert.Equal(1, s.RunningCount);
    }

    [Fact]
    public async Task StartFailure_LeavesNothingRunning()
    {
        var l = new FakeLauncher { Fail = true };
        var s = Make(l);
        await s.ApplyAsync(true);
        Assert.Equal(0, s.RunningCount);
        Assert.NotNull(s.LastError);
    }
}
