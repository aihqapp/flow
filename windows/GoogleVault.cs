using System;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using Microsoft.Win32;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    // Generic credentials belong to the current Windows user. LOCAL_MACHINE
    // keeps this device's Google grant from roaming to another computer.
    internal static class GoogleVault {
        const string Target="aihqapp/Flow Workspace/Google/v1";
        const string Legacy=@"Software\aihqapp\Flow Workspace\Google";
        const string Linked="Linked";
        const int Generic=1, LocalMachine=2, Missing=1168, MaxBlob=2560;
        [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]
        struct Credential {
            public int Flags,Type;
            public string TargetName,Comment;
            public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;
            public int CredentialBlobSize;
            public IntPtr CredentialBlob;
            public int Persist,AttributeCount;
            public IntPtr Attributes;
            public string TargetAlias,UserName;
        }
        [DllImport("advapi32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
        static extern bool CredReadW(string target,int type,int flags,out IntPtr credential);
        [DllImport("advapi32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
        static extern bool CredWriteW(ref Credential credential,int flags);
        [DllImport("advapi32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
        static extern bool CredDeleteW(string target,int type,int flags);
        [DllImport("advapi32.dll")]
        static extern void CredFree(IntPtr ptr);
        static SyncError Error() { return new SyncError("Windows Credential Manager is unavailable or the saved Google login is invalid."); }
        static Map Session(Map data) {
            var client=(Map)data["client"];
            var saved=new Map {
                {"client_id",GoogleDrive.Required(client,"client_id")},
                {"refresh_token",GoogleDrive.Required(client,"refresh_token")}
            };
            if(client.ContainsKey("client_secret")) saved.Add("client_secret",GoogleDrive.Required(client,"client_secret"));
            return new Map {{"account",GoogleDrive.Required(data,"account")},{"client",saved}};
        }
        static Map Read() {
            IntPtr ptr;
            if(!CredReadW(Target,Generic,0,out ptr)) {
                if(Marshal.GetLastWin32Error()==Missing) return null;
                throw Error();
            }
            try {
                var item=(Credential)Marshal.PtrToStructure(ptr,typeof(Credential));
                if(item.CredentialBlobSize<=0 || item.CredentialBlobSize>MaxBlob) throw Error();
                byte[] bytes=new byte[item.CredentialBlobSize];
                try {
                    Marshal.Copy(item.CredentialBlob,bytes,0,bytes.Length);
                    return Session(GoogleDrive.Read(new UTF8Encoding(false,true).GetString(bytes)));
                } finally { Array.Clear(bytes,0,bytes.Length); }
            } finally { CredFree(ptr); }
        }
        internal static void Save(Map data) {
            var session=Session(data);
            byte[] bytes=Encoding.UTF8.GetBytes(GoogleDrive.Json(session));
            var pin=GCHandle.Alloc(bytes,GCHandleType.Pinned);
            try {
                if(bytes.Length>MaxBlob) throw Error();
                var item=new Credential { Type=Generic,TargetName=Target,UserName="Flow",Persist=LocalMachine,
                    CredentialBlob=pin.AddrOfPinnedObject(),CredentialBlobSize=bytes.Length };
                if(!CredWriteW(ref item,0)) throw Error();
            } finally {
                Array.Clear(bytes,0,bytes.Length);
                pin.Free();
            }
            if(GoogleDrive.Json(Read())!=GoogleDrive.Json(session)) throw Error();
        }
        static void RemoveLegacy() {
            using(var key=Registry.CurrentUser.OpenSubKey(Legacy,true))
                if(key!=null) key.DeleteValue(Linked,false);
        }
        // Called under the cross-process sync mutex. Never discard the old
        // DPAPI entry unless the new credential has been read back successfully.
        internal static Map Load() {
            var saved=Read();
            byte[] old;
            using(var key=Registry.CurrentUser.OpenSubKey(Legacy))
                old=key==null ? null : (byte[])key.GetValue(Linked);
            if(old==null) return saved;
            var bytes=ProtectedData.Unprotect(old,Encoding.UTF8.GetBytes(Linked),DataProtectionScope.CurrentUser);
            try {
                var migrated=Session(GoogleDrive.Read(Encoding.UTF8.GetString(bytes)));
                if(saved==null) Save(migrated);
                else if(GoogleDrive.Json(migrated)!=GoogleDrive.Json(saved)) throw Error();
                RemoveLegacy();
                return migrated;
            } finally { Array.Clear(bytes,0,bytes.Length); }
        }
        internal static void SignOut() {
            RemoveLegacy();
            if(!CredDeleteW(Target,Generic,0) && Marshal.GetLastWin32Error()!=Missing) throw Error();
        }
    }
}
