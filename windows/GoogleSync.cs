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
    internal sealed partial class GoogleSync {
        const string Flags = "sound_effects pause_browser_media double_tap_lock double_tap_only cjk_spacing clean_up_what_i_say "
            +"release_microphone_while_idle avoid_bluetooth_microphone labs.live_text labs.faster_live_text "
            +"labs.only_my_languages labs.spoken_formatting labs.spoken_symbols labs.filler_words labs.tech_words "
            +"labs.italian_cleanup labs.history_actions labs.smart_spacing labs.picker_sort_filter labs.appearance "
            +"labs.unload_idle labs.history_stats_strip labs.rise_and_fall_sounds labs.modes_editor labs.dictation_style";
        const string Choices = "sound_theme recording_audio_behavior shortcut_mode chinese_script vocabulary_boost labs.appearance_theme labs.dictation_style_choice";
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
                ReadExtra(key,value);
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
        // Read-only mirror of SettingsSync.swift's PortableProfile. These are validation
        // rules, never a grant to write another setting or send its contents anywhere.
        static readonly HashSet<string> MacFlags=new HashSet<string>((
            "sound_effects pause_browser_media double_tap_lock double_tap_only translate_speak show_dock_icon "
            +"cjk_spacing clean_up_what_i_say paste_with_shift release_microphone_while_idle "
            +"avoid_bluetooth_microphone meetings.enabled meetings.show_recording_indicator "
            +"meetings.live_chapters meetings.stop_when_call_ends meetings.export.descriptive_filenames "
            +"meetings.export.notes_file meetings.calendar.remind screenshots.scale_to_1x "
            +"screenshots.freeze_screen screenshots.window_wallpaper screenshots.window_shadow "
            +"screenshots.copy_only screenshots.image_1x screenshots.hide_desktop_icons screenshots.save_file "
            +"screenshots.copy_file screenshots.quick_access screenshots.confirm_delete "
            +"screenshots.record_save_file screenshots.record_quick_access screenshots.record_copy_file "
            +"screenshots.record_open_editor capture.show_overlays_in_recordings labs.app_model_switching "
            +"labs.live_text labs.faster_live_text labs.meeting_api_status labs.stop_any_call_recording "
            +"labs.vocabulary_files labs.vocabulary_spellings labs.sound_alike_vocabulary "
            +"labs.new_settings_window labs.only_my_languages labs.vocabulary_menu labs.mouse_shortcuts "
            +"labs.unload_idle labs.airpods_stereo labs.dictation_mic labs.copy_only labs.return_to_app "
            +"labs.horizon_typing labs.spoken_formatting labs.spoken_symbols labs.filler_words labs.tech_words "
            +"labs.italian_cleanup labs.clean_up_with_apple_intelligence labs.neutral_voice labs.prompt_rewrite "
            +"labs.skip_short_rewrites labs.second_dictation_shortcut labs.model_switch_shortcut "
            +"labs.more_dictation_shortcuts labs.shortcut_picks_mode labs.history_actions labs.smart_spacing "
            +"labs.picker_sort_filter labs.sided_modifier_chords labs.tap_or_hold labs.toggle_stop_immediately "
            +"labs.double_tap_modifiers labs.hold_through_keys labs.modes_editor labs.benchmark_details "
            +"labs.parakeet_ultra labs.section_key_alone labs.microphone_key labs.history_stats "
            +"labs.history_stats_strip labs.recent_dictations labs.hide_menu_bar_icon labs.start_in_menu_bar "
            +"labs.caps_lock_dictation labs.middle_mouse_dictation labs.cancel_any_mode labs.appearance "
            +"labs.notch_indicator labs.hud_height labs.indicator_follows_mouse labs.liquid_glass_hud "
            +"labs.classic_indicator labs.rise_and_fall_sounds labs.voice_isolation labs.screenshots "
            +"labs.screen_recording labs.annotate_arrow_suggestions labs.screenshot_auto_close "
            +"labs.unified_capture labs.meeting_exclude_dictation labs.meeting_microphone_mute labs.meeting_pause "
            +"labs.hide_meeting_menu_bar_timer labs.output_fixes labs.model_in_place labs.k_quant_models "
            +"labs.picker_downloaded labs.drop_transcribe labs.api_processing labs.api_timestamps "
            +"labs.speakers_only labs.calendar_menu labs.hide_unanswered_invites labs.pause_menu "
            +"labs.dictation_menu labs.voice_prompt labs.stop_phrase labs.signature labs.signature_same_line "
            +"labs.clipboard_phrase labs.dictation_style labs.meeting_shortcut labs.meeting_import_cli "
            +"labs.meeting_retranscribe labs.meeting_lifecycle_events labs.meeting_tags labs.speaker_diarization "
            +"labs.translate labs.keyboard_shortcuts").Split(' '));
        static readonly HashSet<string> MacOptional=new HashSet<string>((
            "dictation_hotkey paste_last_hotkey cancel_hotkey raw_dictation_hotkey second_dictation_hotkey "
            +"model_switch_hotkey translate_hotkey terminal_paste_hotkey meetings.hotkey capture.hotkey "
            +"capture.replay_hotkey screenshots.hotkey screenshots.record_hotkey screenshots.text_hotkey "
            +"screenshots.area_hotkey screenshots.window_hotkey screenshots.screen_hotkey "
            +"screenshots.history_hotkey ui_language").Split(' '));
        static readonly HashSet<string> MacChoices=new HashSet<string>((
            "dictation_hotkey paste_last_hotkey cancel_hotkey raw_dictation_hotkey second_dictation_hotkey "
            +"model_switch_hotkey translate_hotkey terminal_paste_hotkey meetings.hotkey capture.hotkey "
            +"capture.replay_hotkey screenshots.hotkey screenshots.record_hotkey screenshots.text_hotkey "
            +"screenshots.area_hotkey screenshots.window_hotkey screenshots.screen_hotkey "
            +"screenshots.history_hotkey sound_theme recording_audio_behavior shortcut_mode translate_target "
            +"chinese_script vocabulary_boost labs.new_settings_window_icons labs.unload_idle_minutes "
            +"labs.caps_lock_light labs.appearance_theme labs.voice_prompt_phrase labs.stop_phrase_text "
            +"labs.signature_text labs.clipboard_phrase_text labs.dictation_style_choice "
            +"meetings.recording_indicator_corner meetings.calendar.lead_minutes ui_language indicator_position "
            +"capture.transcriber screenshots.max_resolution screenshots.frame_rate screenshots.quality "
            +"screenshots.record_codec screenshots.export_size screenshots.record_kind screenshots.format "
            +"screenshots.timer_seconds screenshots.toolbar_position screenshots.stack_corner "
            +"screenshots.destination").Split(' '));
        static readonly HashSet<string> MacNumbers=new HashSet<string>((
            "sound_effect_volume recording_duck_volume typing_wpm labs.hud_bottom_gap screenshots.jpeg_quality "
            +"screenshots.window_padding").Split(' '));
        static long Count(Map source,string key,long maximum,long minimum=0) {
            var raw=source[key];
            Check(raw is int || raw is long);
            long n=Convert.ToInt64(raw);
            Check(n>=minimum && n<=maximum);
            return n;
        }
        static void Usage(Map usage) {
            var source=(string)usage["source"];
            Check(Guid.ParseExact(source,"D").ToString("D").ToUpperInvariant()==source);
            Count(usage,"day",2932896);
            foreach(var key in new[]{"words","dictations","audioMs"}) {
                long limit=key=="audioMs" ? 100000000000000L : 1000000000000L;
                Count((Map)usage["today"],key,Count((Map)usage["total"],key,limit));
            }
            var accuracy=(Map)Bridge.Get(usage,"accuracy");
            if(accuracy!=null) {
                Count(accuracy,"percent",100);
                Count(accuracy,"measuredAt",253402300799999L,1);
            }
        }
        static string[] Strings(object raw) {
            var items=(object[])raw;
            Check(items.All(x=>x is string));
            return items.Cast<string>().ToArray();
        }
        static void Mode(string key,Map mode) {
            var name=(string)mode["name"];
            Check((key=="global" || key=="mode/"+name) && name.Length>0 && Encoding.UTF8.GetByteCount(name)<=512);
            Strings(mode["applications"]); Strings(mode["hosts"]);
            Check(Strings(mode["transformations"]).All(x=>x=="lowercase" || x=="spongebob-case" || x=="no-trailing-punctuation"));
            var style=(string)Bridge.Get(mode,"style");
            Check(style==null || new[]{"polished","notes","verbatim","casual"}.Contains(style));
            Check(mode["neutral"] is bool && mode["promptRewrite"] is bool && Encoding.UTF8.GetByteCount((string)mode["instructions"])<=65536);
            var corrections=(object[])mode["corrections"];
            var vocabulary=(object[])mode["vocabulary"];
            Check(corrections.Length<=4096 && vocabulary.Length<=4096);
            foreach(Map rule in corrections) Check(rule["matched_phrase"] is string && rule["output"] is string);
            foreach(Map word in vocabulary) { Check(word["term"] is string); Strings(word["sounds_like"]); }
        }
        static void Preference(string key,Map value) {
            bool prompt=key.StartsWith("prompt/",StringComparison.Ordinal);
            if(value==null) { Check(prompt || key.StartsWith("mode/",StringComparison.Ordinal)); return; }
            Check(value.Count==1);
            var tag=value.Keys.Single();
            var payload=(Map)value[tag];
            if(tag=="unset") { Check(MacOptional.Contains(key) && payload.Count==0); return; }
            Check(payload.Count==1);
            var data=payload["_0"];
            switch(tag) {
                case "flag": Check(MacFlags.Contains(key) && data is bool); break;
                case "choice":
                    var text=(string)data;
                    Check(Encoding.UTF8.GetByteCount(text)<=8192);
                    if(prompt) {
                        var name=key.Substring(7);
                        Check(text.Length>0 && name.Length>0 && new System.Globalization.StringInfo(name).LengthInTextElements<=48
                            && name.IndexOfAny("\0\r\n\v\f\u0085\u2028\u2029".ToCharArray())<0);
                    } else Check(MacChoices.Contains(key) && !text.Contains("\0"));
                    break;
                case "number":
                    Check(MacNumbers.Contains(key) && (data is double || data is decimal || data is int || data is long));
                    var number=Convert.ToDouble(data);
                    Check(number>=0 && number<=1000000);
                    break;
                case "mode": Mode(key,(Map)data); break;
                case "list":
                    var items=Strings(data);
                    Check((key=="modeOrder" || key=="labs.auto_languages" || key=="labs.meeting_radar_terms")
                        && items.Length<=1024 && items.All(x=>Encoding.UTF8.GetByteCount(x)<=1024));
                    if(key=="modeOrder") Check(items.Distinct(StringComparer.Ordinal).Count()==items.Length);
                    break;
                default: throw new InvalidDataException();
            }
        }
        static bool SameValue(object a,object b) {
            if(a is Map && b is Map) {
                var x=(Map)a; var y=(Map)b;
                return x.Count==y.Count && x.All(p=>y.ContainsKey(p.Key) && SameValue(p.Value,y[p.Key]));
            }
            if(a is object[] && b is object[]) {
                var left=(object[])a; var right=(object[])b;
                return left.Length==right.Length && left.Zip(right,SameValue).All(equal=>equal);
            }
            if((a is int || a is long || a is double || a is decimal) && (b is int || b is long || b is double || b is decimal))
                return Convert.ToDouble(a)==Convert.ToDouble(b);
            return Object.Equals(a,b);
        }
        static List<Map> Latest(List<Map> versions) {
            return versions.Where(e=>!versions.Any(other=>Includes(Clock(other),Clock(e))&&!Includes(Clock(e),Clock(other)))).ToList();
        }
        internal static string Audit(Dictionary<string,Map> records) {
            try {
                Check(records.Count<=64);
                var devices=new HashSet<Guid>();
                var sources=new HashSet<string>();
                var edits=new Dictionary<string,List<Map>>();
                var old=new HashSet<Tuple<long,long>>();
                foreach(var data in records.Values) {
                    var who=(string)data["device"];
                    Check((int)data["format"]==2 && devices.Add(Guid.ParseExact(who,"D")));
                    var labs=Bridge.Get(data,"deviceLabs");
                    if(labs!=null) {
                        var names=Strings(labs);
                        Check(names.Length<=256 && names.All(n=>System.Text.RegularExpressions.Regex.IsMatch(n,@"\Alabs[.][a-z_0-9]{1,80}\z")));
                    }
                    var usage=(Map)Bridge.Get(data,"usage");
                    if(usage!=null) { Usage(usage); sources.Add((string)usage["source"]); }
                    var legacy=(Map)Bridge.Get(data,"oldFlowV1");
                    if(legacy!=null) old.Add(Tuple.Create(Count(legacy,"words",1000000000000L,1),Count(legacy,"audioMs",100000000000000L,1)));
                    var changes=(Map)data["edits"];
                    Check(changes.Count<=4096);
                    foreach(var pair in changes) {
                        var edit=(Map)pair.Value;
                        Validate(edit,who);
                        Preference(pair.Key,(Map)Bridge.Get(edit,"value"));
                        if(!edits.ContainsKey(pair.Key)) edits.Add(pair.Key,new List<Map>());
                        edits[pair.Key].Add(edit);
                    }
                }
                int compatible=0,settings=0,prompts=0,modes=0,deletions=0,conflicts=old.Count>1?1:0;
                foreach(var pair in edits) {
                    string key=pair.Key;
                    var latest=Latest(pair.Value);
                    var first=Bridge.Get(latest[0],"value");
                    if(!latest.All(e=>SameValue(first,Bridge.Get(e,"value")))) { conflicts++; continue; }
                    if(first==null) deletions++;
                    else if(key.StartsWith("prompt/",StringComparison.Ordinal)) prompts++;
                    else if(key=="global" || key.StartsWith("mode/",StringComparison.Ordinal)) modes++;
                    else {
                        settings++;
                        if(Portable(key) && key!="modeOrder") compatible++;
                    }
                }
                return "Drive v2 records "+devices.Count+" · Settings "+settings+" · Windows allowlist "+compatible+
                    " · Prompts "+prompts+" · Modes "+modes+" · Deletions "+deletions+" · Home sources "+sources.Count+
                    " · Legacy totals "+old.Count+" · Conflicts "+conflicts;
            } catch(Exception) { throw new SyncError("Read-only check failed. Invalid or unsupported v2 data."); }
        }

        internal void Merge(string device,Map baseline,Dictionary<string,Map> records) {
            Audit(records);
            Prior=baseline;
            CarryStyles(baseline);
            var mine=new Map();
            Baseline=new Map(baseline);
            foreach(var record in records) {
                var data=record.Value;
                string who=(string)data["device"];
                var edits=(Map)data["edits"];
                if(Guid.Parse(who)==Guid.Parse(device)) {
                    Check(who==device);
                    // This installation never creates other fields. Refuse to rewrite unexpected data.
                    Check(data.Count==(data.ContainsKey("usage")?4:3) && edits.Keys.All(Portable));
                    mine=new Map(edits); FileId=record.Key;
                }
            }
            Outgoing.Add("device",device); Outgoing.Add("format",2); Outgoing.Add("edits",mine);
            MergeUsage(FileId==null ? null : (Map)Bridge.Get(records[FileId],"usage"));
            var keys=Local.Keys.Union(records.Values.SelectMany(r=>((Map)r["edits"]).Keys))
                .Union(baseline.Keys).Distinct().OrderBy(k=>k=="modeOrder"?1:0).ToList();
            Target=new Map(Local);
            foreach(var key in keys) {
                bool mode=key.StartsWith("mode/",StringComparison.Ordinal);
                bool named=mode || (Prompts!=null && IsPrompt(key));
                if(!Local.ContainsKey(key) && !(mode && Local.ContainsKey("modeOrder")) &&
                    !(IsPrompt(key) && Prompts!=null)) continue;
                object local=Bridge.Get(Local,key);
                var type=Kind(key);
                var previous=(Map)Bridge.Get(baseline,key);
                var versions=records.Values.Select(r=>(Map)Bridge.Get(r["edits"],key)).Where(e=>e!=null).ToList();
                var latest=Latest(versions);
                var clock=new Map();
                foreach(var edit in latest) foreach(var count in Clock(edit))
                    if(!clock.ContainsKey(count.Key)||(int)clock[count.Key]<(int)count.Value) clock[count.Key]=count.Value;
                Check(previous==null || Includes(clock,Clock(previous)));
                object cloud=latest.Count==0 ? null : Contents(latest[0],type);
                Check(latest.All(e=>SameValue(Contents(e,type),cloud)));
                if(latest.Count>0) {
                    if(choices.ContainsKey(key)) Check(((object[])choices[key]).Contains(cloud));
                    if(type=="number") Check(Numeric(key,cloud));
                }
                bool changed=previous!=null ? !SameValue(Contents(previous,type),local)
                    : named && baseline.Count!=0 && local!=null;
                bool remote=previous==null ? latest.Count>0 : !Includes(Clock(previous),clock);
                Check(!(changed && remote && !SameValue(cloud,local)));
                bool write=latest.Count==0 || (changed && !SameValue(cloud,local));
                object target=write ? local : cloud;
                if(key=="modeOrder") {
                    var remaining=new SortedSet<string>(Target.Keys.Where(k=>k.StartsWith("mode/",StringComparison.Ordinal)).Select(k=>k.Substring(5)),StringComparer.Ordinal);
                    var order=Strings(target).Concat(Strings(local)).Where(n=>remaining.Remove(n)).ToList();
                    order.AddRange(remaining);
                    if(!SameValue(order.ToArray(),target)) { target=order.ToArray(); write=true; }
                }
                if(target==null) Target.Remove(key); else Target[key]=target;
                if(!SameValue(target,local)) Patch[key]=target;
                if(write) {
                    clock[device]=1+Convert.ToInt32(Bridge.Get(clock,device));
                    Check(clock.Count<=128 && (int)clock[device]<=1000000000);
                }
                var next=new Map {{"seen",clock}};
                if(target!=null) next["value"]=new Map {{type,new Map {{"_0",target}}}};
                Preference(key,(Map)Bridge.Get(next,"value"));
                Baseline[key]=next;
                if(write) { mine[key]=next; Publish=true; }
            }
            Check(mine.Count<=4096);
        }

        // Match SettingsStore's bundled CLI boundary. No path or command is supplied by Drive.
        internal static Map Settings(Map patch=null) {
            return HostReport(patch==null ? "settings list --json" : "settings apply - --json",patch);
        }
        // Only a failed preflight read is safe to retry. Exchange also reads
        // settings, including after a write whose outcome may be uncertain.
        internal sealed class PreflightUnavailable : SyncError {
            internal PreflightUnavailable() : base("Waiting for Flow Voice. Retrying sync shortly…") {}
        }
        internal static Map ReadBeforeExchange() {
            return HostReport("settings list --json",null,true);
        }
        static Map HostReport(string command,Map patch=null,bool preflight=false) {
            using(var child=new Process()) {
                child.StartInfo=new ProcessStartInfo(Bridge.Sibling("FlowVoice.exe"),command) {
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
                if(!child.WaitForExit(15000)) {
                    child.Kill();
                    if(preflight) throw new PreflightUnavailable();
                    throw new SyncError("Flow Voice did not respond. Check settings before retrying.");
                }
                if(child.ExitCode!=0) {
                    if(preflight) throw new PreflightUnavailable();
                    throw new SyncError("Settings unavailable. Start Flow Voice and check its settings.");
                }
                return GoogleDrive.Read(output.Result);
            }
        }
        internal static bool Equal(Map a,Map b) {
            return SameValue(a,b);
        }
        // Drive may finalize metadata after returning the uploaded content.
        // Accept version drift only for identical records and a stable relist.
        internal static SortedDictionary<string,string> VerifySnapshot(GoogleDrive drive,
            SortedDictionary<string,string> before,Dictionary<string,Map> records) {
            var after=drive.List();
            if(before.SequenceEqual(after)) return after;
            Check(before.Keys.SequenceEqual(after.Keys));
            foreach(var item in after)
                if(item.Value!=before[item.Key]) Check(Equal(records[item.Key],drive.Fetch(item.Key)));
            Check(after.SequenceEqual(drive.List()));
            return after;
        }
        internal void Exchange(GoogleDrive drive,Map state,CancellationToken stop,Action<Map> backup) {
            ExchangeWithHost(drive,state,stop,backup,Settings);
        }
        internal void ExchangeWithHost(GoogleDrive drive,Map state,CancellationToken stop,Action<Map> backup,Func<Map,Map> host) {
            var versions=drive.List();
            var records=versions.Keys.ToDictionary(k=>k,k=>drive.Fetch(k));
            Merge((string)state["device"],(Map)state["baseline"],records);
            var patch=HostPatch();
            // Count this device's proposed contribution exactly once. Do not
            // expose it to the UI until the write and its readback succeed.
            var proposed=new Dictionary<string,Map>(records);
            if(Publish) proposed[FileId??String.Empty]=Outgoing;
            var totals=Totals(proposed);
            versions=VerifySnapshot(drive,versions,records);
            stop.ThrowIfCancellationRequested();
            if(Publish||Patch.Count>0) Check(Unchanged(host(null)));
            if(Publish) {
                Check(FileId!=null || versions.Count<64);
                stop.ThrowIfCancellationRequested();
                var id=drive.Publish(FileId,Outgoing);
                var updated=drive.List();
                Check((FileId==null ? !versions.ContainsKey(id) : id==FileId) && updated.ContainsKey(id));
                // Other uploads can finish metadata processing while ours is
                // in flight. Apply the same identity and content checks used
                // before publishing. Never replay the write.
                versions[id]=updated[id];
                Check(versions.Keys.SequenceEqual(updated.Keys));
                var confirmed=drive.Fetch(id);
                Check(Equal(confirmed,Outgoing));
                records[id]=confirmed;
                versions=versions.SequenceEqual(updated) ? updated : VerifySnapshot(drive,versions,records);
            }
            if(Patch.Count>0) {
                stop.ThrowIfCancellationRequested();
                VerifySnapshot(drive,versions,records);
                Check(Unchanged(host(null)));
                backup(Backup());
                stop.ThrowIfCancellationRequested();
                if(patch.Count>0) host(patch);
                var applied=new GoogleSync(host(null));
                Check(Equal(HostOnly(Target),applied.Local));
            }
            if(Prompts!=null) state["prompts"]=Target.Where(p=>IsPrompt(p.Key)).ToDictionary(p=>p.Key.Substring(7),p=>p.Value);
            state["usage"]=totals;
            state["baseline"]=Baseline;
        }
    }
}
