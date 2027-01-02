using System;
using System.Globalization;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed partial class GooglePane {
        // All access is under the same per-user mutex as sync and sign out.
        // Reset on account transition so one account never imports another
        // account's retained work, even if a network exchange fails.
        const string UsageOwner="usage-owner-v1";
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
            var delta=HostReport(String.Format(CultureInfo.InvariantCulture,"flow-usage {0} {1}",since,id));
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
            Usage(next);
            state["usageSince"]=Count(delta,"since",253402300799999L);
            state["usageId"]=Count(delta,"id",Int64.MaxValue);
            if(Convert.ToInt64(((Map)next["total"])["dictations"])==0) return;
            contribution=next;
            state["localUsage"]=next;
        }
        void MergeUsage(Map remote) {
            if(contribution==null) {
                if(remote!=null) Outgoing["usage"]=remote;
                return;
            }
            if(remote!=null) {
                Check(Object.Equals(remote["source"],contribution["source"]) && !remote.ContainsKey("accuracy"));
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
