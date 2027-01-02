using System;
using System.IO;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Threading;
using Microsoft.Win32;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed partial class GooglePane : StackPanel {
        const string Root=@"Software\aihqapp\Flow Workspace\Google";
        string verified;
        Map previous;
        DateTime nextCheck;
        bool syncing;
        internal event Action TotalsUpdated;
        const string ResumeKey="workspace-sync-v1";
        string generation;
        static bool CurrentGrant(Map opt,string key,string token) {
            return opt!=null && !String.IsNullOrEmpty(key) && !String.IsNullOrEmpty(token)
                && Bridge.Text(opt,"owner")==key && Bridge.Text(opt,"generation")==token;
        }
        readonly CheckBox remember=new CheckBox { Content="Resume sync when I reopen the workspace",Margin=new Thickness(0,12,0,11) };
        bool resumeRequested, closing, deferred;
        readonly TextBlock status=HomePane.HomeText("",13), account=HomePane.HomeText("Signed out",13);
        readonly DockPanel identity=new DockPanel { LastChildFill=true, Margin=new Thickness(0,0,0,9) };
        readonly Button login, sync, logout, cancel, check;
        readonly UIElement preferenceSection;
        readonly TextBlock setup=HomePane.HomeText("Choose the Google Desktop OAuth client JSON used on your other devices. Enable the Drive API for that project and finish sign-in in your browser.",13);
        readonly DispatcherTimer timer=new DispatcherTimer { Interval=TimeSpan.FromSeconds(3) };
        readonly bool isolated=!String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR"))
            || !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_ENGINE_DIR"));
        CancellationTokenSource work;
        bool linked;
        sealed class SyncBusy : SyncError {
            internal SyncBusy() : base("Another Flow window is syncing. Try again later.") {}
        }
        static bool CanDefer(Exception error,bool write,string token,bool cancelled) {
            return write && !cancelled && !String.IsNullOrEmpty(token) &&
                (error is SyncBusy || error is GoogleSync.PreflightUnavailable);
        }
        static string LockName { get { return @"Global\FlowGoogleSync-"+WindowsIdentity.GetCurrent().User.Value; } }
        static void Exclusive(Action action) {
            using(var mutex=new Mutex(false,LockName)) {
                try { if(!mutex.WaitOne(0)) throw new SyncBusy(); }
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
                store.SetValue(key,ProtectedData.Protect(Encoding.UTF8.GetBytes(GoogleDrive.Json(data)),
                    Encoding.UTF8.GetBytes(key),DataProtectionScope.CurrentUser),RegistryValueKind.Binary);
            }
        }
        internal GooglePane() {
            Margin=new Thickness(22,18,22,18);
            MaxWidth=850;
            HorizontalAlignment=HorizontalAlignment.Stretch;
            var mark=HomePane.Icon("\uE895",20);
            mark.Margin=new Thickness(0,0,10,0);
            Children.Add(Kit.Row(mark,HomePane.Heading("Settings sync",20)));
            var intro=HomePane.HomeText("Keep your Flow Voice preferences and usage totals in sync across devices through your private Google Drive app data.");
            intro.Margin=new Thickness(0,10,0,14);
            Children.Add(intro);

            var connection=new StackPanel { Margin=new Thickness(0,0,0,14) };
            Children.Add(connection);
            var icon=HomePane.Icon("\uE77B",25);
            avatarImage.Visibility=Visibility.Collapsed;
            avatarImage.Clip=new System.Windows.Media.EllipseGeometry(new Point(12,12),12,12);
            AvatarChanged+=image=>icon.Visibility=image==null?Visibility.Visible:Visibility.Collapsed;
            var avatar=new Border {
                Width=42,Height=42,CornerRadius=new CornerRadius(21),
                BorderBrush=Kit.Edge,BorderThickness=new Thickness(1),
                Background=Kit.Pair("#F5F5F5","#242424"),
                Child=new Grid {Children={icon,avatarImage}}
            };
            avatar.Margin=new Thickness(0,0,10,0);
            DockPanel.SetDock(avatar,Dock.Left);
            icon.HorizontalAlignment=HorizontalAlignment.Center;
            icon.VerticalAlignment=VerticalAlignment.Center;
            identity.Children.Add(avatar);
            var name=new StackPanel {VerticalAlignment=VerticalAlignment.Center};
            name.Children.Add(HomePane.Heading("Google account",14));
            name.Children.Add(identityLabel);
            name.Children.Add(account);
            identity.Children.Add(name);
            connection.Children.Add(identity);
            setup.Margin=new Thickness(0,0,0,9);
            connection.Children.Add(setup);

            login=Kit.Btn("Sign in with Google",Choose,true);
            login.ToolTip="Choose a Google Desktop OAuth client JSON and sign in through your browser.";
            check=Kit.Btn("Check Google connection",()=>{ if(linked) Start(null,false); else Choose(); });
            logout=Kit.Btn("Sign out",SignOut);
            cancel=Kit.Btn("Cancel",()=>{ Stop(); });
            var connectionActions=new DockPanel();
            DockPanel.SetDock(logout,Dock.Right);
            logout.Margin=new Thickness(6,3,0,3);
            connectionActions.Children.Add(logout);
            connectionActions.Children.Add(Actions(login,check,cancel));
            connection.Children.Add(connectionActions);
            status.Margin=new Thickness(0,9,0,0);
            var statusVisibility=new Style(typeof(ScrollViewer));
            var emptyStatus=new DataTrigger { Binding=new Binding("Text") { Source=status }, Value="" };
            emptyStatus.Setters.Add(new Setter(VisibilityProperty,Visibility.Collapsed));
            statusVisibility.Triggers.Add(emptyStatus);
            connection.Children.Add(new ScrollViewer {
                Content=status, VerticalScrollBarVisibility=ScrollBarVisibility.Auto,
                MaxHeight=120, Style=statusVisibility
            });

            Children.Add(new Border {Height=1,Background=Kit.Edge,Margin=new Thickness(0,0,0,14)});
            var settings=Section("Optional preference sync");
            preferenceSection=Children[Children.Count-1];
            settings.Children.Add(HomePane.HomeText("Sign-in and connection checks leave your Drive app data unchanged. Enable sync to exchange settings with your other linked devices.",13));
            settings.Children.Add(remember);
            sync=Kit.Btn("Enable sync",EnableSync,true);
            library=Kit.Btn("Synced prompts and usage",Library);
            settings.Children.Add(Actions(sync,library));

            var privacy=new StackPanel { Margin=new Thickness(0,2,0,0) };
            Children.Add(privacy);
            privacy.Children.Add(HomePane.HomeText("Sync includes writing styles, app and site rules, vocabulary, corrections, saved prompts, usage totals and the latest saved reading score. Windows counts completed dictations from retained History.",13));
            var local=HomePane.HomeText("Recordings, transcripts, shortcut keys and credentials stay on this PC. Flow stores your Google sign-in in Windows Credential Manager.",13);
            local.Margin=new Thickness(0,6,0,0);
            privacy.Children.Add(local);

            timer.Tick+=delegate { if(work==null && syncing) Start(null,true); };
            RefreshLink();
        }

        StackPanel Section(string title=null) {
            var panel=new StackPanel();
            if(title!=null) {
                var heading=HomePane.Heading(title,16);
                heading.Margin=new Thickness(0,0,0,7);
                panel.Children.Add(heading);
            }
            var card=HomePane.Card(panel,new Thickness(16,13,16,13));
            card.Margin=new Thickness(0,0,0,12);
            Children.Add(card);
            return panel;
        }

        static WrapPanel Actions(params Button[] buttons) {
            var row=new WrapPanel();
            foreach(var button in buttons) {
                button.Margin=new Thickness(0,3,6,3);
                row.Children.Add(button);
            }
            return row;
        }
        internal void Resume() {
            RefreshLink();
            if(isolated || !linked || work!=null || syncing) return;
            verified=generation=null;
            try {
                Exclusive(()=>{
                    var opt=Load(ResumeKey);
                    var session=GoogleVault.Load();
                    if(opt==null || session==null || !session.ContainsKey("account")) return;
                    var key=Identity(session);
                    if(Bridge.Text(opt,"account")!=key || Load(key)==null) return;
                    // Upgrade an existing explicit resume choice under the same
                    // mutex that guards exchanges, pause and sign-out.
                    if(!opt.ContainsKey("generation") && !opt.ContainsKey("owner")) {
                        opt["owner"]=key;
                        opt["generation"]=Guid.NewGuid().ToString();
                        Save(ResumeKey,opt);
                    }
                    var token=Bridge.Text(opt,"generation");
                    if(!CurrentGrant(opt,key,token)) return;
                    generation=token;
                    verified=key;
                });
                if(verified==null) return;
                remember.IsChecked=resumeRequested=syncing=true;
                Start(null,true);
            } catch(Exception) { status.Text="Sync paused. Check the connection before resuming."; }
        }
        void ForgetResume() {
            resumeRequested=false;
            try { Exclusive(()=>{
                if(CurrentGrant(Load(ResumeKey),verified,generation)) Save(ResumeKey,new Map());
            }); }
            catch(Exception) { status.Text="Could not clear automatic sync. Check the connection before reopening Flow."; }
        }
        void RefreshLink() {
            if(work==null && !syncing) linked=false;
            if(isolated) status.Text="Account linking is unavailable in isolated test profiles.";
            else try {
                // An active session checks identity and consent under the
                // exchange lock. A second probe here races other workspaces.
                if(work==null && !syncing) Exclusive(()=>linked=GoogleVault.Load()!=null);
                account.Text=syncing ? "Two-way sync enabled" :
                    linked ? "Google linked · Read-only" : "Signed out";
            } catch(SyncBusy e) {
                account.Text="Google sync busy";
                status.Text=e.Message;
                linked=true;
            } catch(Exception) {
                account.Text="Saved Google sign-in unavailable";
                status.Text="Check Windows Credential Manager and close any other syncing workspace before retrying.";
                linked=true;
            }
            if(!linked && work==null) ClearIdentity();
            RefreshControls(!isolated);
        }
        void RefreshControls(bool allowConnection) {
            login.IsEnabled=allowConnection&&!linked&&work==null;
            check.IsEnabled=allowConnection&&work==null&&!syncing;
            logout.IsEnabled=linked&&work==null;
            sync.IsEnabled=linked&&verified!=null&&work==null;
            library.IsEnabled=sync.IsEnabled;
            remember.IsEnabled=sync.IsEnabled && !syncing;
            sync.Content=syncing ? "Pause sync" : "Enable sync";
            cancel.IsEnabled=work!=null;
            setup.Visibility=linked || !allowConnection ? Visibility.Collapsed : Visibility.Visible;
            identity.Visibility=linked ? Visibility.Visible : Visibility.Collapsed;
            login.Visibility=linked ? Visibility.Collapsed : Visibility.Visible;
            check.Visibility=linked && !syncing ? Visibility.Visible : Visibility.Collapsed;
            logout.Visibility=linked ? Visibility.Visible : Visibility.Collapsed;
            cancel.Visibility=work!=null ? Visibility.Visible : Visibility.Collapsed;
            preferenceSection.Visibility=linked ? Visibility.Visible : Visibility.Collapsed;
        }
        internal void Stop() {
            timer.Stop();
            syncing=false;
            if(work!=null) work.Cancel();
        }
        internal void CloseWorkspace() { closing=true; Stop(); ClearIdentity(); }
        void SignOut() {
            Stop();
            verified=null;
            ClearIdentity();
            try { Exclusive(()=>{ Save(ResumeKey,new Map()); ResetUsageOwner(); GoogleVault.SignOut(); }); status.Text="Signed out. Local and cloud preferences were kept."; }
            catch(Exception) { status.Text="Could not remove the login. Retry after any current sync finishes."; }
            RefreshLink();
        }
        void Choose() {
            var dialog=new OpenFileDialog {Filter="Desktop OAuth client (*.json)|*.json",CheckFileExists=true};
            if(dialog.ShowDialog()==true) Start(dialog.FileName,false);
        }
        void EnableSync() {
            if(syncing) { Stop(); status.Text="Sync paused. Connection checks are read-only."; ForgetResume(); RefreshLink(); return; }
            if(verified==null || !linked || isolated) return;
            if(MessageBox.Show("Allow changes to local preferences and this device’s Google Drive app data? Existing cloud settings take priority on first connection. Flow saves a local snapshot before applying changes. Sync includes your custom prompts and aggregate word, dictation and audio duration counts from retained History. Local changes are checked every three seconds and remote changes every minute while this workspace is open.",
                "Enable two-way sync?",MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)!=MessageBoxResult.Yes) return;
            resumeRequested=remember.IsChecked==true;
            generation=null;
            syncing=true;
            previous=null;
            Start(null,true);
        }
        async void Start(string path,bool write) {
            if(isolated || work!=null || write!=syncing || (write && verified==null)) return;
            timer.Stop();
            work=new CancellationTokenSource();
            if(!write) verified=null;
            RefreshLink();
            var stop=work.Token;
            bool updated=false;
            if(!write) status.Text=path==null ? "Checking Google Drive…" : "Finish sign-in in your browser…";
            try {
                string result=null;
                await Task.Run(()=>Exclusive(()=>result=Run(path,write,stop)));
                stop.ThrowIfCancellationRequested();
                if(result!=null) PresentIdentity();
                updated=write && result!=null;
                if(result!=null) status.Text=result+" · "+DateTime.Now.ToShortTimeString();
                else if(deferred) status.Text="Sync resumed. Waiting for the next remote check.";
                deferred=false;
            } catch(Exception e) {
                // No exchange started, so there is no write to replay. Retry
                // only an existing grant. Run checks it again under the mutex.
                if(CanDefer(e,write,generation,stop.IsCancellationRequested)) {
                    deferred=true;
                    status.Text=e is SyncBusy ? "Another Flow window is syncing. Retrying shortly…" : e.Message;
                    return;
                }
                deferred=false;
                syncing=false;
                status.Text=stop.IsCancellationRequested ? "Cancelled. Sync is off." :
                    e is SyncError ? e.Message : "Google check failed. Check your connection, Desktop OAuth client and Drive API. Sign out and reconnect if access expired.";
                if(write && !closing) ForgetResume();
            } finally {
                work.Dispose(); work=null;
                RefreshLink();
                if(syncing&&linked) timer.Start();
                if(updated && TotalsUpdated!=null) TotalsUpdated();
            }
        }
        static string Identity(Map session) {
            using(var hash=SHA256.Create()) return BitConverter.ToString(hash.ComputeHash(
                Encoding.UTF8.GetBytes(((Map)session["client"])["client_id"]+"|"+session["account"])));
        }
        GoogleDrive Connect(Map session,CancellationToken stop) {
            var drive=new GoogleDrive(stop);
            drive.Connect((Map)session["client"]);
            var profile=drive.Account();
            var id=GoogleDrive.Required(profile,"permissionId");
            if(session.ContainsKey("account") && id!=(string)session["account"])
                throw new SyncError("Google account mismatch. Sign out and reconnect.");
            session["account"]=id;
            stop.ThrowIfCancellationRequested();
            GoogleVault.Save(session);
            verifiedEmail=Bridge.Text(profile,"emailAddress");
            verifiedLink=Bridge.Text(profile,"photoLink");
            return drive;
        }
        string Run(string path,bool write,CancellationToken stop) {
            var session=GoogleVault.Load();
            if((session==null)!=(path!=null)) throw new SyncError("Account changed in another workspace. Try again.");
            if(!write) {
                if(session==null) {
                    try { session=new Map {{"client",GoogleDrive.Client(path)}}; }
                    catch(Exception) { throw new SyncError("Choose a Google Desktop OAuth client JSON file."); }
                    Connect(session,stop);
                    session=GoogleVault.Load();
                }
                var drive=Connect(session,stop);
                var summary=drive.CheckConnection();
                stop.ThrowIfCancellationRequested();
                verified=Identity(session);
                return "Google login, refresh and account verified. Read-only check · "+summary;
            }
            var key=Identity(session);
            if(key!=verified) throw new SyncError("Google account changed. Check the connection again.");
            stop.ThrowIfCancellationRequested();
            // Only explicit Enable starts without a grant. A timer from another
            // session must stop after pause, sign-out or replacement consent.
            if(generation==null) {
                generation=Guid.NewGuid().ToString();
                Save(ResumeKey,new Map {{"owner",key},{"generation",generation}});
            } else if(!CurrentGrant(Load(ResumeKey),key,generation)) {
                throw new SyncError("Sync authorization changed in another workspace. Check the connection again.");
            }
            var plan=new GoogleSync(GoogleSync.ReadBeforeExchange());
            var state=Load(key)??new Map {{"device",Guid.NewGuid().ToString().ToUpperInvariant()},{"baseline",new Map()}};
            plan.MigrateStyles=!state.ContainsKey("nativeStylesMigrated");
            plan.CarryStyles((Map)state["baseline"]);
            plan.IncludePrompts((Map)Bridge.Get(state,"prompts")??new Map());
            if(previous!=null && GoogleSync.Equal(previous,plan.Local) && DateTime.UtcNow<nextCheck) return null;
            IncludeAccuracy(state,key);
            plan.IncludeUsage(state,key);
            ClearPendingScore(state);
            Save(key,state);
            plan.Exchange(Connect(session,stop),state,stop,local=>{
                // Replaying first sync after host apply must not replace the
                // original snapshot with the already restored preferences.
                if(((Map)state["baseline"]).Count==0 && Load(key+"-backup")!=null) return;
                Save(key+"-backup",local);
            });
            state["nativeStylesMigrated"]=true;
            Save(key,state);
            if(previous==null && resumeRequested)
                Save(ResumeKey,new Map {{"owner",key},{"generation",generation},{"account",key}});
            previous=plan.Target;
            nextCheck=DateTime.UtcNow.AddMinutes(1);
            return "Synced "+plan.Local.Count+" preferences · "+plan.Patch.Count+" restored";
        }
    }
}
