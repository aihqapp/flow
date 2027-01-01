using System;
using System.IO;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;
using Microsoft.Win32;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed class GooglePane : StackPanel {
        const string Root=@"Software\aihqapp\Flow Workspace\Google";
        const string Session="Linked";
        readonly TextBlock status=Kit.Label("Signed out"), account=Kit.Label("",16,true);
        readonly Button login, sync, logout, cancel;
        readonly DispatcherTimer timer=new DispatcherTimer { Interval=TimeSpan.FromMinutes(1) };
        readonly bool isolated=!String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR"))
            || !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_ENGINE_DIR"));
        CancellationTokenSource work;
        bool linked;
        static string LockName { get { return @"Global\FlowGoogleSync-"+WindowsIdentity.GetCurrent().User.Value; } }
        static void Exclusive(Action action) {
            using(var mutex=new Mutex(false,LockName)) {
                try { if(!mutex.WaitOne(0)) throw new SyncError("Another Flow window is syncing. Try again later."); }
                catch(AbandonedMutexException) {}
                try { action(); } finally { mutex.ReleaseMutex(); }
            }
        }
        static Map Load(string key) {
            using(var store=Registry.CurrentUser.OpenSubKey(Root)) {
                var bytes=store==null ? null : (byte[])store.GetValue(key);
                return bytes==null ? null : GoogleDrive.Read(Encoding.UTF8.GetString(
                    ProtectedData.Unprotect(bytes,Encoding.UTF8.GetBytes(key),DataProtectionScope.CurrentUser)));
            }
        }
        static void Save(string key,Map data) {
            using(var store=Registry.CurrentUser.CreateSubKey(Root)) {
                if(data==null) store.DeleteValue(key,false);
                else store.SetValue(key,ProtectedData.Protect(Encoding.UTF8.GetBytes(GoogleDrive.Json(data)),
                    Encoding.UTF8.GetBytes(key),DataProtectionScope.CurrentUser),RegistryValueKind.Binary);
            }
        }
        internal GooglePane() {
            Margin=new Thickness(15,28,15,15);
            Children.Add(Kit.Label("Settings sync with Google",23,true));
            Children.Add(Kit.Label("Use the same Google Desktop OAuth client as on your Mac. Enable the Drive API for that project. Choose the client JSON when signing in, then authorize in your browser."));
            Children.Add(Kit.Label("Signing in transfers supported sound, dictation, formatting and Labs preferences to private Google Drive app data. Existing cloud values take priority on first connection. Flow saves a local snapshot before applying changes."));
            Children.Add(Kit.Label("History, audio, projects, permissions, shortcut keys, prompts, writing modes and credentials are excluded. Sync checks every minute while this workspace is open. Signing out removes the saved login and keeps local and cloud preferences."));
            Children.Add(account);
            login=Kit.Btn("Sign in with Google",Choose,true);
            sync=Kit.Btn("Sync now",()=>Start(null));
            logout=Kit.Btn("Sign out",SignOut);
            cancel=Kit.Btn("Cancel",Stop);
            Children.Add(Kit.Row(login,sync,logout,cancel));
            Children.Add(status);
            timer.Tick+=delegate { if(work==null && linked) Start(null); };
            RefreshLink();
        }
        internal void Resume() { if(linked && work==null) Start(null); }
        void RefreshLink() {
            linked=false;
            if(isolated) status.Text="Account linking is unavailable in isolated test profiles.";
            else try {
                var link=Load(Session);
                linked=link!=null;
                account.Text=linked ? "Linked · "+Bridge.Text(link,"email") : "";
            } catch(Exception) {
                account.Text="Saved Google sign-in unavailable";
                status.Text="Sign out to remove the unreadable login before reconnecting.";
                linked=true;
            }
            login.IsEnabled=!isolated&&!linked&&work==null;
            sync.IsEnabled=logout.IsEnabled=linked&&work==null;
            cancel.IsEnabled=work!=null;
        }
        internal void Stop() {
            timer.Stop();
            if(work!=null) work.Cancel();
        }
        void SignOut() {
            Stop();
            try { Exclusive(()=>Save(Session,null)); status.Text="Signed out. Local and cloud preferences were kept."; }
            catch(Exception) { status.Text="Could not remove the login. Retry after any current sync finishes."; }
            RefreshLink();
        }
        void Choose() {
            var dialog=new OpenFileDialog {Filter="Desktop OAuth client (*.json)|*.json",CheckFileExists=true};
            if(dialog.ShowDialog()==true) Start(dialog.FileName);
        }
        async void Start(string path) {
            if(isolated || work!=null) return;
            timer.Stop();
            work=new CancellationTokenSource();
            RefreshLink();
            var stop=work.Token;
            status.Text=path==null ? "Checking settings…" : "Finish sign-in in your browser…";
            bool retry=true;
            try {
                string result=null;
                await Task.Run(()=>Exclusive(()=>result=Run(path,stop)));
                status.Text=result+" · "+DateTime.Now.ToShortTimeString();
            } catch(Exception e) {
                retry=!stop.IsCancellationRequested && !(e is SyncError);
                status.Text=stop.IsCancellationRequested ? "Sync paused. Select Sync now to resume." :
                    e is SyncError ? e.Message : "Sync failed. Check your connection, Desktop OAuth client and Drive API. Sign out and reconnect if access expired.";
            } finally {
                work.Dispose(); work=null;
                RefreshLink();
                if(retry&&linked) timer.Start();
            }
        }
        static string Run(string path,CancellationToken stop) {
            var session=Load(Session);
            if((session==null)!=(path!=null)) throw new SyncError("Account changed in another workspace. Try again.");
            if(session==null) {
                try { session=new Map {{"client",GoogleDrive.Client(path)}}; }
                catch(Exception) { throw new SyncError("Choose a Google Desktop OAuth client JSON file."); }
            }
            var drive=new GoogleDrive(stop);
            var client=(Map)session["client"];
            drive.Connect(client);
            var info=drive.Account();
            var id=GoogleDrive.Required(info,"permissionId");
            if(path==null && id!=(string)session["account"]) throw new SyncError("Google account mismatch. Sign out and reconnect.");
            session["account"]=id; session["email"]=Bridge.Text(info,"emailAddress");
            string key;
            using(var hash=SHA256.Create()) key=BitConverter.ToString(hash.ComputeHash(
                Encoding.UTF8.GetBytes(client["client_id"]+"|"+id)));
            stop.ThrowIfCancellationRequested();
            Save(Session,session);
            var state=Load(key)??new Map {{"device",Guid.NewGuid().ToString().ToUpperInvariant()},{"baseline",new Map()}};
            Save(key,state);
            var plan=new GoogleSync(GoogleSync.Settings());
            plan.Exchange(drive,state,stop,local=>Save(key+"-backup",local));
            Save(key,state);
            return "Synced "+plan.Local.Count+" preferences · "+plan.Patch.Count+" restored";
        }
    }
}
