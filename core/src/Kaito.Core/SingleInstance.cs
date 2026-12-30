namespace Kaito.Core;

/// <summary>One kaito-core per Windows session, via a named mutex's existence; on the Mac per data folder, via a locked file.</summary>
public static class SingleInstance
{
    const string Name = @"Local\Kaito.Core";

    public static bool TryAcquire(out IDisposable handle)
    {
        if (OperatingSystem.IsMacOS())
        {
            Directory.CreateDirectory(CorePaths.DataDir);
            try
            {
                handle = new FileStream(Path.Combine(CorePaths.DataDir, "core.lock"), FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None);
                return true;
            }
            catch (IOException) { handle = Stream.Null; return false; }
        }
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
