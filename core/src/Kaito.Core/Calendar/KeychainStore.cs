using System.Runtime.InteropServices;
using System.Text;

namespace Kaito.Core.Calendar;

/// <summary>The Mac's login keychain, generic passwords under the service "Kaito". Only Kaito.Core reads them without asking.
/// ponytail: these calls are deprecated but work without a paid signature; the newer keychain needs one.</summary>
public sealed unsafe partial class KeychainStore : ISecretStore
{
    const string Security = "/System/Library/Frameworks/Security.framework/Security";
    const string CoreFoundation = "/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation";
    const int NotFound = -25300;
    static readonly byte[] Service = "Kaito"u8.ToArray();

    public string? Read(string target)
    {
        var account = Encoding.UTF8.GetBytes(target);
        var r = SecKeychainFindGenericPassword(0, (uint)Service.Length, Service, (uint)account.Length, account, out var len, out var data, 0);
        if (r == NotFound) return null;
        Check(r, "read");
        try { return Encoding.UTF8.GetString((byte*)data, (int)len); }
        finally { _ = SecKeychainItemFreeContent(0, data); }
    }

    public void Write(string target, string secret)
    {
        var account = Encoding.UTF8.GetBytes(target);
        var bytes = Encoding.UTF8.GetBytes(secret);
        try
        {
            if (Find(account) is var item and not 0)
            {
                try { Check(SecKeychainItemModifyAttributesAndData(item, 0, (uint)bytes.Length, bytes), "write"); }
                finally { CFRelease(item); }
            }
            else Check(SecKeychainAddGenericPassword(0, (uint)Service.Length, Service, (uint)account.Length, account, (uint)bytes.Length, bytes, 0), "write");
        }
        finally { Array.Clear(bytes); }
    }

    public void Delete(string target)
    {
        var item = Find(Encoding.UTF8.GetBytes(target));
        if (item == 0) return;
        try { Check(SecKeychainItemDelete(item), "delete"); }
        finally { CFRelease(item); }
    }

    /// <summary>The entry itself (0 = none), without reading the secret.</summary>
    static nint Find(byte[] account)
    {
        var r = SecKeychainFindGenericPassword(0, (uint)Service.Length, Service, (uint)account.Length, account, 0, 0, out var item);
        if (r == NotFound) return 0;
        Check(r, "find");
        return item;
    }

    // IOException, as with Credential Manager: callers treat it as "the store refused"
    static void Check(int status, string what) { if (status != 0) throw new IOException($"keychain {what} {status}"); }

    [LibraryImport(Security)]
    private static partial int SecKeychainFindGenericPassword(nint keychain, uint serviceLength, byte[] service, uint accountLength, byte[] account, out uint length, out nint data, nint item);

    [LibraryImport(Security)]
    private static partial int SecKeychainFindGenericPassword(nint keychain, uint serviceLength, byte[] service, uint accountLength, byte[] account, nint length, nint data, out nint item);

    [LibraryImport(Security)]
    private static partial int SecKeychainAddGenericPassword(nint keychain, uint serviceLength, byte[] service, uint accountLength, byte[] account, uint length, byte[] data, nint item);

    [LibraryImport(Security)]
    private static partial int SecKeychainItemModifyAttributesAndData(nint item, nint attributes, uint length, byte[] data);

    [LibraryImport(Security)]
    private static partial int SecKeychainItemDelete(nint item);

    [LibraryImport(Security)]
    private static partial int SecKeychainItemFreeContent(nint attributes, nint data);

    [LibraryImport(CoreFoundation)]
    private static partial void CFRelease(nint item);
}
