using System;
using System.Collections.Generic;
using System.Linq;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed partial class GoogleSync {
        const string Global="dictation_processing.default_mode", Modes="dictation_processing.modes";
        readonly Map originals=new Map();
        internal Map Target, Prompts, Prior;
        internal bool MigrateStyles;
        static bool IsPrompt(string key) { return key.StartsWith("prompt/",StringComparison.Ordinal); }
        static bool Portable(string key) {
            return Flags.Split(' ').Contains(key)||Choices.Split(' ').Contains(key)||IsPrompt(key)
                ||key=="global"||key=="modeOrder"||key.StartsWith("mode/",StringComparison.Ordinal)
                ||key=="typing_wpm"||key=="recording_duck_volume"||key=="sound_effect_volume";
        }
        static string Kind(string key) {
            if(Flags.Split(' ').Contains(key)) return "flag";
            if(MacNumbers.Contains(key)) return "number";
            if(key=="modeOrder") return "list";
            if(key=="global"||key.StartsWith("mode/",StringComparison.Ordinal)) return "mode";
            return "choice";
        }
        static bool Numeric(string key,object value) {
            if(!(value is int || value is long || value is double || value is decimal)) return false;
            double n=Convert.ToDouble(value);
            return key=="typing_wpm" ? n>=10 && n<=200 && n==Math.Floor(n) : n>=0 && n<=1;
        }
        static object Contents(Map edit,string type) {
            return Bridge.Get(edit,"value")==null ? null : Raw(edit,type);
        }
        internal void IncludePrompts(Map prompts) {
            Prompts=prompts;
            foreach(var pair in prompts) Local.Add("prompt/"+pair.Key,pair.Value);
        }
        // Earlier Windows hosts held styles only in the encrypted baseline.
        // Restore the missing override locally without publishing a deletion.
        // Merge replaces this pending patch if a newer cloud edit arrives.
        internal void CarryStyles(Map checkpoint) {
            if(!MigrateStyles) return;
            foreach(var pair in originals) {
                if(((Map)pair.Value).ContainsKey("flow_style")) continue;
                var revision=Bridge.Get(checkpoint,pair.Key) as Map;
                if(revision==null) continue;
                var style=Bridge.Get(Contents(revision,"mode"),"style");
                if(style!=null) {
                    ((Map)Local[pair.Key])["style"]=style;
                    Patch[pair.Key]=Local[pair.Key];
                }
            }
        }
        static Map HostOnly(Map data) {
            return data.Where(p=>!IsPrompt(p.Key)).ToDictionary(p=>p.Key,p=>p.Value);
        }
        static readonly string[] Builtins={"lowercase","spongebob-case","no-trailing-punctuation"};
        static object[] Items(Map row,string field) { return (object[])(Bridge.Get(row,field)??new object[0]); }
        static Map SelectFields(Map row,params string[] keys) {
            return keys.ToDictionary(key=>key,key=>row[key]);
        }
        void AddMode(string key,Map row) {
            // Never serialize an engine mode directly. It may contain local
            // commands, provider configuration, speech options or other secrets.
            var value=new Map {
                {"name",row["name"]},{"applications",Items(row,"applications")},{"hosts",Items(row,"browser_hosts")},
                {"neutral",Bridge.Get(row,"neutral_voice")??false},{"promptRewrite",Bridge.Get(row,"prompt_rewrite")??false},
                {"instructions",Bridge.Get(Bridge.Get(row,"post_processing"),"prompt")??""},
                {"transformations",Items(row,"transformations").Where(t=>Builtins.Contains(t)).ToArray()},
                {"corrections",Items(row,"replacements").Select(x=>SelectFields((Map)x,"matched_phrase","output")).ToArray()},
                {"vocabulary",Items(row,"vocabulary").Select(x=>x is string ? new Map {{"term",x},{"sounds_like",new object[0]}}
                    : new Map {{"term",((Map)x)["term"]},{"sounds_like",Items((Map)x,"sounds_like")}}).ToArray()}
            };
            if(Bridge.Get(row,"flow_style")!=null) value["style"]=row["flow_style"];
            Mode(key,value);
            originals.Add(key,row);
            Local.Add(key,value);
        }
        void ReadExtra(string key,object value) {
            if(key==Global && value is Map) AddMode("global",(Map)value);
            if(key==Modes && value is object[]) {
                var list=((object[])value).Cast<Map>().ToList();
                foreach(var row in list) AddMode("mode/"+row["name"],row);
                Local.Add("modeOrder",list.Select(row=>(string)row["name"]).ToArray());
            }
            if(Portable(key) && MacNumbers.Contains(key) && Numeric(key,value)) Local.Add(key,value);
        }
        Map ApplyMode(string key) {
            var before=(Map)Bridge.Get(originals,key)??new Map();
            if(!Patch.ContainsKey(key)) return before;
            var value=(Map)Target[key];
            var result=new Map(before);
            result["name"]=value["name"];
            result["applications"]=value["applications"];
            result["browser_hosts"]=value["hosts"];
            result["replacements"]=Items(value,"corrections").Select(x=>SelectFields((Map)x,"matched_phrase","output")).ToArray();
            result["vocabulary"]=Items(value,"vocabulary").Select(x=>SelectFields((Map)x,"term","sounds_like")).ToArray();
            var old=Items(before,"transformations");
            if(!SameValue(old.Where(t=>Builtins.Contains(t)).ToArray(),value["transformations"]))
                result["transformations"]=Items(value,"transformations").Concat(old.Where(t=>!Builtins.Contains(t))).ToArray();
            if(Bridge.Get(value,"style")==null) result.Remove("flow_style");
            else result["flow_style"]=value["style"];
            result["neutral_voice"]=value["neutral"];
            result["prompt_rewrite"]=value["promptRewrite"];
            var post=new Map((Map)Bridge.Get(before,"post_processing")??new Map());
            // A change of target also changes whose dictation could reach
            // an existing rewrite provider. Never broaden that permission.
            bool scopeChanged=!SameValue(Items(before,"applications"),value["applications"]) ||
                !SameValue(Items(before,"browser_hosts"),value["hosts"]);
            if(!Object.Equals(Bridge.Get(post,"prompt")??"",value["instructions"]) ||
                (scopeChanged && Object.Equals(Bridge.Get(post,"enabled"),true))) {
                post["prompt"]=value["instructions"];
                post["enabled"]=false;
                result["post_processing"]=post;
            }
            return result;
        }
        internal Map HostPatch() {
            // Routing also depends on precedence and on fallback to the
            // global mode. A remote change must never silently redirect
            // dictation to an existing local executable or rewrite service.
            bool routing=Patch.ContainsKey("modeOrder");
            foreach(var pair in Patch.Where(p=>p.Key=="global" || p.Key.StartsWith("mode/",StringComparison.Ordinal))) {
                var before=Bridge.Get(Local,pair.Key) as Map;
                var after=pair.Value as Map;
                if(before==null || after==null || !SameValue(before["applications"],after["applications"]) ||
                    !SameValue(before["hosts"],after["hosts"])) routing=true;
            }
            if(routing && originals.Values.Cast<Map>().Any(m=>
                Items(m,"transformations").Any(t=>!Builtins.Contains(t)) ||
                Object.Equals(Bridge.Get(Bridge.Get(m,"post_processing"),"enabled"),true)))
                throw new SyncError("Sync paused. Review local commands and enabled rewrite providers before syncing changes to app rules or mode order.");
            var changes=HostOnly(Patch);
            if(changes.Remove("global")) changes[Global]=ApplyMode("global");
            bool reorder=changes.Remove("modeOrder");
            foreach(var key in changes.Keys.Where(k=>k.StartsWith("mode/",StringComparison.Ordinal)).ToList()) {
                changes.Remove(key);
                reorder=true;
            }
            if(reorder) changes[Modes]=Strings(Target["modeOrder"]).Select(n=>ApplyMode("mode/"+n)).ToArray();
            return changes;
        }
        bool Unchanged(Map report) {
            var fresh=new GoogleSync(report);
            fresh.MigrateStyles=MigrateStyles;
            fresh.CarryStyles(Prior);
            return Equal(HostOnly(Local),fresh.Local) && Equal(originals,fresh.originals);
        }
        Map Backup() {
            var copy=new Map(Local);
            copy["originalModes"]=originals;
            return copy;
        }
    }
}
