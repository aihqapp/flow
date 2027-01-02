using System;
using System.Globalization;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed partial class GooglePane {
        // All access is under the same per-user mutex as sync and sign out.
        // Reset on account transition so one account never imports another
        // account's retained work, even if a network exchange fails.
        const string UsageOwner="usage-owner-v1";
        const string AccuracyKey="home-accuracy-v1";
        Map isolatedScore;
        internal Map LocalAccuracy() {
            if(isolated) return isolatedScore;
            var local=Load(AccuracyKey);
            return local==null ? null : (Map)Bridge.Get(local,"score");
        }
        internal void SaveAccuracy(int percent) {
            if(percent<0 || percent>100) throw new ArgumentOutOfRangeException("percent");
            var score=new Map {{"percent",percent},{"measuredAt",DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()}};
            if(isolated) { isolatedScore=score; return; }
            var data=new Map {{"score",score}};
            // Bind this measurement to the authorization active at completion.
            // An offline test must not later upload to a newly linked account.
            if(syncing && verified!=null && generation!=null) {
                data["owner"]=verified;
                data["generation"]=generation;
            }
            Save(AccuracyKey,data);
        }
        void IncludeAccuracy(Map state,string key) {
            BindAccuracy(state,Load(AccuracyKey),key,generation);
        }
        static void BindAccuracy(Map state,Map local,string key,string token) {
            // A failed connection may leave a preflight checkpoint behind.
            // Never treat a checkpoint as authority to upload a reading.
            ClearPendingScore(state);
            if(CurrentGrant(local,key,token)) state["accuracy"]=local["score"];
        }
        static void ClearPendingScore(Map state) {
            state.Remove("accuracy");
            var usage=(Map)Bridge.Get(state,"localUsage");
            if(usage==null || !usage.ContainsKey("accuracy")) return;
            // Keep the retry identity even if the only contribution is a score.
            // The live contribution and the persisted counters must not alias.
            var counters=new Map(usage);
            counters.Remove("accuracy");
            state["localUsage"]=counters;
        }
        internal static void ResetUsageOwner() { Save(UsageOwner,new Map {{"owner",""}}); }
        internal static long UsageFloor(string key) {
            var owner=Load(UsageOwner);
            if(owner!=null && (string)owner["owner"]==key) return Convert.ToInt64(owner["floor"]);
            long floor=owner==null ? 0 : DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()+1;
            Save(UsageOwner,new Map {{"owner",key},{"floor",floor}});
            return floor;
        }
    }
    internal sealed partial class GoogleSync {
        Map contribution;
        internal void IncludeUsage(Map state,string key) {
            long floor=GooglePane.UsageFloor(key);
            long since=Convert.ToInt64(Bridge.Get(state,"usageSince"));
            long id=Convert.ToInt64(Bridge.Get(state,"usageId"));
            if(floor>since) { since=floor; id=0; }
            var delta=HostReport(String.Format(CultureInfo.InvariantCulture,"flow-usage {0} {1}",since,id),null,true);
            AddUsage(state,delta);
        }
        static Map Sum(Map a,Map b) {
            var result=new Map();
            foreach(var field in new[]{"words","audioMs","dictations"})
                result[field]=checked(Convert.ToInt64(a[field])+Convert.ToInt64(b[field]));
            return result;
        }
        // Persist the cursor together with its counts before any network
        // mutation. Retrying a failed upload reuses the local snapshot.
        internal void AddUsage(Map state,Map delta) {
            var next=AccumulateUsage(state,delta);
            if(next.ContainsKey("accuracy") || Convert.ToInt64(((Map)next["total"])["dictations"])!=0) contribution=next;
        }
        static Map AccumulateUsage(Map state,Map delta) {
            var prior=(Map)Bridge.Get(state,"localUsage");
            var day=Count(delta,"day",2932896);
            // The cursor and all other host metadata are local only.
            Check(((Map)delta["total"]).Count==3 && ((Map)delta["today"]).Count==3);
            var next=new Map {
                {"source",prior==null ? Guid.NewGuid().ToString("D").ToUpperInvariant() : prior["source"]},
                {"total",delta["total"]},{"today",delta["today"]},{"day",day}
            };
            Usage(next);
            if(prior!=null) {
                Usage(prior);
                next["total"]=Sum((Map)prior["total"],(Map)next["total"]);
                if(Convert.ToInt64(prior["day"])==day)
                    next["today"]=Sum((Map)prior["today"],(Map)next["today"]);
            }
            var accuracy=(Map)Bridge.Get(state,"accuracy");
            if(prior!=null) accuracy=LatestAccuracy(accuracy,(Map)Bridge.Get(prior,"accuracy"));
            if(accuracy!=null) next["accuracy"]=ScoreOnly(accuracy);
            Usage(next);
            state["usageSince"]=Count(delta,"since",253402300799999L);
            state["usageId"]=Count(delta,"id",Int64.MaxValue);
            if(accuracy!=null || Convert.ToInt64(((Map)next["total"])["dictations"])!=0) state["localUsage"]=next;
            return next;
        }
        static Map LatestAccuracy(Map current,Map candidate) {
            if(candidate==null) return current;
            return current==null || Convert.ToInt64(candidate["measuredAt"])>Convert.ToInt64(current["measuredAt"])
                ? candidate : current;
        }
        static Map ScoreOnly(Map score) {
            return new Map {{"percent",Count(score,"percent",100)},
                {"measuredAt",Count(score,"measuredAt",253402300799999L,1)}};
        }
        void MergeUsage(Map remote) {
            if(contribution==null) {
                if(remote!=null) Outgoing["usage"]=remote;
                return;
            }
            if(remote!=null) {
                Check(Object.Equals(remote["source"],contribution["source"]));
                var latest=LatestAccuracy((Map)Bridge.Get(remote,"accuracy"),(Map)Bridge.Get(contribution,"accuracy"));
                if(latest!=null) contribution["accuracy"]=ScoreOnly(latest);
                var previous=(Map)remote["total"];
                var current=(Map)contribution["total"];
                foreach(var field in new[]{"words","audioMs","dictations"})
                    Check(Convert.ToInt64(previous[field])<=Convert.ToInt64(current[field]));
            }
            Outgoing["usage"]=contribution;
            if(!SameValue(remote,contribution)) Publish=true;
        }
    }
}
