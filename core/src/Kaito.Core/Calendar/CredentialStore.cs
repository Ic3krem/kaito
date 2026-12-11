using System.Runtime.InteropServices;
using System.Text;

namespace Kaito.Core.Calendar;

/// <summary>Where refresh tokens and private ICS addresses live. Tests swap in a dictionary.</summary>
public interface ISecretStore
{
    string? Read(string target);
    void Write(string target, string secret);
    void Delete(string target);
}

/// <summary>Windows Credential Manager, generic credentials, this user on this PC (CRED_PERSIST_LOCAL_MACHINE).</summary>
public sealed unsafe partial class CredentialStore : ISecretStore
{
    const uint CredTypeGeneric = 1, PersistLocalMachine = 2, ErrorNotFound = 1168;
    const int MaxBlob = 5 * 512; // CRED_MAX_CREDENTIAL_BLOB_SIZE

    public string? Read(string target)
    {
        if (!CredReadW(target, CredTypeGeneric, 0, out var p))
            return Marshal.GetLastPInvokeError() == ErrorNotFound ? null : throw new IOException($"CredRead {Marshal.GetLastPInvokeError()}");
        try { return Encoding.UTF8.GetString(p->CredentialBlob, (int)p->CredentialBlobSize); }
        finally { CredFree(p); }
    }

    public void Write(string target, string secret)
    {
        var bytes = Encoding.UTF8.GetBytes(secret);
        // ponytail: one credential holds 2560 bytes; split across targets if a provider's refresh tokens ever outgrow it.
        if (bytes.Length > MaxBlob) throw new IOException("secret too large for Credential Manager");
        var name = Marshal.StringToHGlobalUni(target);
        var user = Marshal.StringToHGlobalUni("Kaito");
        try
        {
            fixed (byte* blob = bytes)
            {
                var c = new Credential
                {
                    Type = CredTypeGeneric, TargetName = name, UserName = user, Persist = PersistLocalMachine,
                    CredentialBlobSize = (uint)bytes.Length, CredentialBlob = blob,
                };
                if (!CredWriteW(&c, 0)) throw new IOException($"CredWrite {Marshal.GetLastPInvokeError()}");
            }
        }
        finally
        {
            Marshal.FreeHGlobal(name);
            Marshal.FreeHGlobal(user);
            Array.Clear(bytes);
        }
    }

    public void Delete(string target)
    {
        if (!CredDeleteW(target, CredTypeGeneric, 0) && Marshal.GetLastPInvokeError() != ErrorNotFound)
            throw new IOException($"CredDelete {Marshal.GetLastPInvokeError()}");
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Credential
    {
        public uint Flags, Type;
        public nint TargetName, Comment;
        public long LastWritten;
        public uint CredentialBlobSize;
        public byte* CredentialBlob;
        public uint Persist, AttributeCount;
        public nint Attributes, TargetAlias, UserName;
    }

    [LibraryImport("advapi32.dll", EntryPoint = "CredReadW", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool CredReadW(string target, uint type, uint flags, out Credential* cred);

    [LibraryImport("advapi32.dll", EntryPoint = "CredWriteW", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool CredWriteW(Credential* cred, uint flags);

    [LibraryImport("advapi32.dll", EntryPoint = "CredDeleteW", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool CredDeleteW(string target, uint type, uint flags);

    [LibraryImport("advapi32.dll", EntryPoint = "CredFree")]
    private static partial void CredFree(void* buffer);
}
