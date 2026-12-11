namespace Kiro.Core;

/// <summary>One kiro-core per Windows session, via a named mutex's existence.</summary>
public static class SingleInstance
{
    const string Name = @"Local\Kiro.Core";

    public static bool TryAcquire(out IDisposable handle)
    {
        var m = new Mutex(false, Name, out var createdNew);
        if (createdNew)
        {
            handle = m;
            return true;
        }
        m.Dispose();
        handle = m;
        return false;
    }
}
