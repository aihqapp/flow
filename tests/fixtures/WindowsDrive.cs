// Compiled only by windows-live-drive.ps1. Never part of the workspace.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using System.Threading;
using Map=System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed partial class GoogleDrive {
        GoogleDrive(Guid fixture) : this(CancellationToken.None) {
            Name="flow-test-"+fixture.ToString("N")+".json";
        }
        static void Require(bool ok,[System.Runtime.CompilerServices.CallerLineNumber] int line=0) {
            if(!ok) {
                Console.Error.WriteLine("Fixture assertion at line "+line);
                throw new InvalidOperationException();
            }
        }
        void DeleteCreated(string id,string device) {
            Require(Name.StartsWith("flow-test-") && ListNamed(Name).ContainsKey(id));
            Require(Required(Fetch(id),"device")==device);
            var req=(HttpWebRequest)WebRequest.Create(Api+"/drive/v3/files/"+id);
            req.Method="DELETE";
            req.AllowAutoRedirect=false;
            req.Timeout=25000;
            req.Headers[HttpRequestHeader.Authorization]="Bearer "+token;
            using(var response=(HttpWebResponse)req.GetResponse())
                Require(response.StatusCode==HttpStatusCode.NoContent);
        }
        sealed class Device {
            internal readonly string Id=Guid.NewGuid().ToString("D").ToUpperInvariant();
            internal Map baseline=new Map();
            Map usage=new Map();
            internal bool sound;
            internal string prompt;
            internal string file;
            Map Host(Map patch) {
                if(patch!=null) {
                    Require(patch.Count==1 && patch.ContainsKey("sound_effects"));
                    sound=(bool)patch["sound_effects"];
                }
                var setting=new Map {{"key","sound_effects"},{"available",true},{"writable",true},{"value",sound}};
                return new Map {{"settings",new object[]{setting}}};
            }
            // Interrupt after publication, before applying the restored settings
            // or saving the baseline. Retry with the same identity and counts.
            internal void Recover(GoogleDrive drive) {
                Require(drive.Name.StartsWith("flow-test-") && file==null && !sound);
                var state=new Map {{"device",Id},{"baseline",baseline}};
                for(int i=0;i<3;i++) {
                    var sync=new GoogleSync(Host(null));
                    sync.IncludePrompts(new Map());
                    var count=i==0 ? 1 : 0;
                    var delta=new Map {{"dictations",count},{"words",3*count},{"audioMs",900*count}};
                    sync.AddUsage(usage,new Map {{"since",12},{"id",1},{"day",42},{"total",delta},{"today",delta}});
                    var checkpoint=Json(state);
                    var counters=Json(usage);
                    bool backed=false;
                    try {
                        sync.ExchangeWithHost(drive,state,CancellationToken.None,original=>{
                            Require((bool)original["sound_effects"]==(i==2));
                            backed=true;
                            if(i==0) throw new OperationCanceledException();
                        },patch=>{
                            var report=Host(patch);
                            if(i==1 && patch!=null) throw new OperationCanceledException();
                            return report;
                        });
                        Require(i==2 && backed && !sync.Publish && sound);
                    } catch(OperationCanceledException) {
                        Require(i<2 && backed && sync.Publish==(i==0) && sound==(i==1));
                        state=Read(checkpoint);
                        usage=Read(counters);
                        Require(((Map)state["baseline"]).Count==0);
                    }
                    var id=drive.ListNamed(drive.Name).Keys.Single(k=>Required(drive.Fetch(k),"device")==Id);
                    Require(file==null || file==id);
                    file=id;
                    Require(GoogleSync.Equal(drive.Fetch(file),sync.Outgoing));
                }
                baseline=(Map)state["baseline"];
                prompt=(string)((Map)state["prompts"])["Test"];
                Require(Convert.ToInt64(((Map)state["usage"])["dictations"])==2);
                Console.WriteLine("PASS checkpoint recovery after publish and host apply, readback and single contribution");
            }
            internal void Sync(GoogleDrive drive,bool stable=false) {
                var current=drive.ListNamed(drive.Name);
                var records=current.Keys.ToDictionary(id=>id,id=>drive.Fetch(id));
                var setting=new Map {{"key","sound_effects"},{"available",true},{"writable",true},{"value",sound}};
                var sync=new GoogleSync(new Map {{"settings",new object[]{setting}}});
                var prompts=new Map();
                if(prompt!=null) prompts["Test"]=prompt;
                sync.IncludePrompts(prompts);
                var increment=usage.Count==0 ? 1 : 0;
                var counts=new Map {{"dictations",increment},{"words",3*increment},{"audioMs",900*increment}};
                sync.AddUsage(usage,new Map {{"since",12},{"id",1},{"day",42},{"total",counts},{"today",counts}});
                sync.Merge(Id,baseline,records);
                Require(sync.FileId==file);
                if(stable) Require(!sync.Publish && sync.Patch.Count==0);
                if(sync.Publish) {
                    Require(file==null || Required(records[file],"device")==Id);
                    string written=drive.Publish(file,sync.Outgoing);
                    Require(file==null ? !current.ContainsKey(written) : written==file);
                    file=written;
                    Require(GoogleSync.Equal(drive.Fetch(file),sync.Outgoing));
                }
                sound=(bool)sync.Target["sound_effects"];
                prompt=(string)Bridge.Get(sync.Target,"prompt/Test");
                baseline=sync.Baseline;
            }
        }
        public static int Main(string[] args) {
            if(args.Length!=1 || args[0]!="--live-disposable") return 2;
            var drive=new GoogleDrive(Guid.NewGuid());
            var a=new Device {sound=true,prompt="Synthetic one"};
            var b=new Device();
            try {
                var session=GoogleVault.Load();
                var client=(Map)session["client"];
                Require(client.ContainsKey("refresh_token"));
                drive.Connect(client);
                Require(Required(drive.Account(),"permissionId")==Required(session,"account"));
                var production=new GoogleDrive(CancellationToken.None);
                production.token=drive.token;
                var prior=production.List();
                Require(!prior.Keys.Intersect(drive.ListNamed(drive.Name).Keys).Any() && drive.ListNamed(drive.Name).Count==0);
                try {
                    a.Sync(drive); b.Recover(drive);
                    Require(b.sound && b.prompt==a.prompt);
                    b.sound=false; b.prompt="Synthetic two";
                    b.Sync(drive); a.Sync(drive);
                    Require(!a.sound && a.prompt==b.prompt && a.file!=b.file);
                    a.prompt=null; a.Sync(drive); b.Sync(drive);
                    Require(b.prompt==null);
                    var before=drive.ListNamed(drive.Name);
                    var data=before.Keys.ToDictionary(id=>id,id=>drive.Fetch(id));
                    var totals=GoogleSync.Totals(data);
                    Require(Convert.ToInt64(totals["words"])==6 && Convert.ToInt64(totals["dictations"])==2);
                    var snapshot=GoogleSync.VerifySnapshot(drive,before,data);
                    if(!before.SequenceEqual(snapshot)) Console.WriteLine("Server versions advanced during readback");
                    var mismatched=new SortedDictionary<string,string>(snapshot,StringComparer.Ordinal);
                    mismatched[a.file]="old";
                    var changed=new Dictionary<string,Map>(data);
                    changed[a.file]=new Map();
                    bool refused=false;
                    try { GoogleSync.VerifySnapshot(drive,mismatched,changed); }
                    catch(SyncError) { refused=true; }
                    Require(refused);
                    a.Sync(drive,true); b.Sync(drive,true);
                    foreach(var item in data) Require(GoogleSync.Equal(item.Value,drive.Fetch(item.Key)));
                    Require(snapshot.Count==2 && snapshot.SequenceEqual(drive.ListNamed(drive.Name)));
                    Console.WriteLine("PASS Drive create, restore, reverse edit, deletion revision, usage totals and stable repeat");
                } finally {
                    foreach(var id in drive.ListNamed(drive.Name).Keys) {
                        var device=Required(drive.Fetch(id),"device");
                        Require(!prior.ContainsKey(id) && (device==a.Id || device==b.Id));
                        drive.DeleteCreated(id,device);
                    }
                    Require(drive.ListNamed(drive.Name).Count==0);
                    Require(prior.SequenceEqual(production.List()));
                    Console.WriteLine("PASS disposable records removed and original record versions unchanged");
                }
                return 0;
            } catch(Exception e) {
                Console.Error.WriteLine("Drive test failed at "+drive.Stage+" HTTP "+drive.LastStatus+" "+e.GetType().Name);
                foreach(var frame in new System.Diagnostics.StackTrace(e,true).GetFrames()??new System.Diagnostics.StackFrame[0])
                    if(frame.GetMethod().Module==typeof(GoogleDrive).Module)
                        Console.Error.WriteLine(frame.GetMethod().Name+" line "+frame.GetFileLineNumber());
                return 1;
            }
        }
    }
}
