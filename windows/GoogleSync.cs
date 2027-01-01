using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    // A Windows subset of PortableProfile. Never treat an unavailable key as a deletion.
    internal sealed class GoogleSync {
        const string Flags = "sound_effects pause_browser_media double_tap_lock double_tap_only cjk_spacing clean_up_what_i_say "
            +"release_microphone_while_idle avoid_bluetooth_microphone labs.live_text labs.faster_live_text "
            +"labs.only_my_languages labs.spoken_formatting labs.spoken_symbols labs.filler_words labs.tech_words "
            +"labs.italian_cleanup labs.history_actions labs.smart_spacing labs.picker_sort_filter labs.appearance "
            +"labs.unload_idle labs.history_stats_strip labs.rise_and_fall_sounds labs.modes_editor";
        const string Choices = "sound_theme recording_audio_behavior shortcut_mode chinese_script vocabulary_boost labs.appearance_theme";
        readonly Map choices=new Map();
        internal readonly Map Local=new Map(), Patch=new Map(), Outgoing=new Map();
        internal Map Baseline;
        internal string FileId;
        internal bool Publish;
        internal GoogleSync(Map report) {
            foreach(Map item in (object[])report["settings"]) {
                var key=(string)item["key"];
                if(!Object.Equals(Bridge.Get(item,"available"),true) || !Object.Equals(Bridge.Get(item,"writable"),true)) continue;
                object value=Bridge.Get(item,"value");
                if(value is bool && Flags.Split(' ').Contains(key)) Local.Add(key,value);
                if(value is string && Choices.Split(' ').Contains(key)) {
                    var options=Bridge.Get(item,"choices") as object[];
                    if(options!=null && options.Contains(value)) { choices[key]=options; Local.Add(key,value); }
                }
            }
            if(Local.Count==0) throw new SyncError("No supported preferences are available. Start Flow Voice and try again.");
        }
        static void Check(bool ok) { if(!ok) throw new SyncError("Sync paused. Check the account for conflicting edits or incompatible settings."); }
        static Map Clock(Map edit) { return (Map)edit["seen"]; }
        static bool Includes(Map a,Map b) {
            return b.All(x=>a.ContainsKey(x.Key) && (int)a[x.Key]>=(int)x.Value);
        }
        static object Raw(Map edit,string type) {
            var value=(Map)edit["value"];
            Check(value.Count==1);
            return ((Map)value[type])["_0"];
        }
        static void Validate(Map edit,string device) {
            var clock=Clock(edit);
            Check(clock.ContainsKey(device) && clock.Count<=128);
            foreach(var pair in clock) {
                Guid id;
                Check(Guid.TryParseExact(pair.Key,"D",out id) && pair.Value is int && (int)pair.Value>0 && (int)pair.Value<=1000000000);
            }
        }
        internal void Merge(string device,Map baseline,Dictionary<string,Map> records) {
            var sources=new HashSet<Guid>();
            var mine=new Map();
            Baseline=new Map(baseline);
            foreach(var record in records) {
                var data=record.Value;
                string who=(string)data["device"];
                Check((int)data["format"]==2 && sources.Add(Guid.ParseExact(who,"D")));
                var edits=(Map)data["edits"];
                Check(edits.Count<=4096);
                foreach(var pair in edits) Validate((Map)pair.Value,who);
                if(who==device) {
                    // This installation never creates other fields. Refuse to rewrite unexpected data.
                    Check(data.Count==3 && edits.Keys.All(k=>Flags.Split(' ').Contains(k)||Choices.Split(' ').Contains(k)));
                    mine=new Map(edits); FileId=record.Key;
                }
            }
            Outgoing.Add("device",device); Outgoing.Add("format",2); Outgoing.Add("edits",mine);
            foreach(var pair in Local) {
                string key=pair.Key,type=pair.Value is bool?"flag":"choice";
                var previous=(Map)Bridge.Get(baseline,key);
                var versions=records.Values.Select(r=>(Map)Bridge.Get(r["edits"],key)).Where(e=>e!=null).ToList();
                var latest=versions.Where(e=>!versions.Any(other=>Includes(Clock(other),Clock(e))&&!Includes(Clock(e),Clock(other)))).ToList();
                var clock=new Map();
                foreach(var edit in latest) foreach(var count in Clock(edit))
                    if(!clock.ContainsKey(count.Key)||(int)clock[count.Key]<(int)count.Value) clock[count.Key]=count.Value;
                Check(previous==null || Includes(clock,Clock(previous)));
                object cloud=latest.Count==0 ? null : Raw(latest[0],type);
                Check(latest.All(e=>Object.Equals(Raw(e,type),cloud)));
                if(latest.Count>0) Check(type=="flag" ? cloud is bool : cloud is string && ((object[])choices[key]).Contains(cloud));
                bool changed=previous!=null && !Object.Equals(Raw(previous,type),pair.Value);
                bool newRemote=previous!=null && !Includes(Clock(previous),clock);
                Check(!(changed && newRemote && !Object.Equals(cloud,pair.Value)));
                bool write=latest.Count==0 || (changed && !Object.Equals(cloud,pair.Value));
                var target=write ? pair.Value : cloud;
                if(!Object.Equals(target,pair.Value)) Patch[key]=target;
                if(write) {
                    clock[device]=1+Convert.ToInt32(Bridge.Get(clock,device));
                    Check(clock.Count<=128 && (int)clock[device]<=1000000000);
                }
                var next=new Map {{"value",new Map {{type,new Map {{"_0",target}}}}},{"seen",clock}};
                Baseline[key]=next;
                if(write) { mine[key]=next; Publish=true; }
            }
        }

        // Match SettingsStore's bundled CLI boundary. No path or command is supplied by Drive.
        internal static Map Settings(Map patch=null) {
            using(var child=new Process()) {
                child.StartInfo=new ProcessStartInfo(Bridge.Sibling("FlowVoice.exe"),
                    patch==null ? "settings list --json" : "settings apply - --json") {
                    CreateNoWindow=true,UseShellExecute=false,RedirectStandardInput=true,RedirectStandardOutput=true,
                    RedirectStandardError=true,StandardOutputEncoding=new UTF8Encoding(false,true)
                };
                child.Start();
                var output=child.StandardOutput.ReadToEndAsync();
                child.BeginErrorReadLine();
                if(patch!=null) {
                    var bytes=Encoding.UTF8.GetBytes(GoogleDrive.Json(patch));
                    child.StandardInput.BaseStream.Write(bytes,0,bytes.Length);
                }
                child.StandardInput.Close();
                if(!child.WaitForExit(15000)) { child.Kill(); throw new SyncError("Flow Voice did not respond. Check settings before retrying."); }
                if(child.ExitCode!=0) throw new SyncError("Settings unavailable. Start Flow Voice and check its settings.");
                return GoogleDrive.Read(output.Result);
            }
        }
        internal static bool Equal(Map a,Map b) {
            return a.Count==b.Count && a.All(pair=>b.ContainsKey(pair.Key)&&Object.Equals(pair.Value,b[pair.Key]));
        }
        internal void Exchange(GoogleDrive drive,Map state,CancellationToken stop,Action<Map> backup) {
            var versions=drive.List();
            var records=versions.Keys.ToDictionary(k=>k,k=>drive.Fetch(k));
            Merge((string)state["device"],(Map)state["baseline"],records);
            if(Publish||Patch.Count>0) {
                Check(versions.SequenceEqual(drive.List()));
                Check(Equal(Local,new GoogleSync(Settings()).Local));
            }
            if(Publish) {
                Check(FileId!=null || versions.Count<64);
                var id=drive.Publish(FileId,Outgoing);
                var updated=drive.List();
                Check((FileId==null ? !versions.ContainsKey(id) : id==FileId) && updated.ContainsKey(id)
                    && versions.Where(p=>p.Key!=id).SequenceEqual(updated.Where(p=>p.Key!=id)));
                var confirmed=drive.Fetch(id);
                Check(GoogleDrive.Json(confirmed)==GoogleDrive.Json(Outgoing));
            }
            if(Patch.Count>0) {
                stop.ThrowIfCancellationRequested();
                Check(Equal(Local,new GoogleSync(Settings()).Local));
                backup(Local);
                stop.ThrowIfCancellationRequested();
                Settings(Patch);
                var expected=new Map(Local);
                foreach(var pair in Patch) expected[pair.Key]=pair.Value;
                Check(Equal(expected,new GoogleSync(Settings()).Local));
            }
            state["baseline"]=Baseline;
        }
    }
}
