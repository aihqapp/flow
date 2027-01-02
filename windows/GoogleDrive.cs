using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal class SyncError : Exception { internal SyncError(string message) : base(message) {} }
    internal sealed partial class GoogleDrive {
        const string Api = "https://www.googleapis.com";
        readonly string Name = "flow-voice-sync-v2.json";
        const string Scope = "https://www.googleapis.com/auth/drive.appdata";
        internal static string Json(object value) { return new JavaScriptSerializer().Serialize(value); }
        internal static Map Read(string text) { return (Map)new JavaScriptSerializer().DeserializeObject(text); }
        internal static string Required(Map data, string key) {
            var s = data[key] as string;
            if (String.IsNullOrWhiteSpace(s) || s.Any(Char.IsControl)) throw new InvalidDataException();
            return s;
        }
        static string Form(Map data) {
            return String.Join("&",data.Select(kv=>kv.Key+"="+Uri.EscapeDataString((string)kv.Value)));
        }
        static string Safe(byte[] data) { return Convert.ToBase64String(data).TrimEnd('=').Replace('+','-').Replace('/','_'); }
        static string Random() {
            byte[] bytes = new byte[32];
            using (var rng=RandomNumberGenerator.Create()) rng.GetBytes(bytes);
            return Safe(bytes);
        }
        internal static string Callback(string header, string host, string state) {
            var lines=header.Split(new[]{"\r\n"},StringSplitOptions.None);
            var words=lines[0].Split(' ');
            var hosts=lines.Skip(1).Where(l=>l.StartsWith("Host:",StringComparison.OrdinalIgnoreCase)).ToList();
            if(words.Length!=3 || words[0]!="GET" || !words[1].StartsWith("/?",StringComparison.Ordinal)
                || words[2]!="HTTP/1.1" || hosts.Count!=1 || hosts[0].Substring(5).Trim()!=host) return null;
            var query=new Dictionary<string,string>();
            foreach(var field in words[1].Substring(2).Split('&')) {
                var pair=field.Split(new[]{'='},2);
                if(pair.Length!=2) return null;
                var name=WebUtility.UrlDecode(pair[0]);
                if(query.ContainsKey(name)) return null;
                query[name]=WebUtility.UrlDecode(pair[1]);
            }
            if(query.ContainsKey("state") && query["state"]==state && query.ContainsKey("error") && !query.ContainsKey("code"))
                throw new SyncError(query["error"]=="access_denied" ?
                    "Google callback · access_denied. Sign in again to grant app data access." :
                    "Google callback · authorization failed. Check the Desktop client.");
            return query.ContainsKey("state") && query["state"]==state && !query.ContainsKey("error")
                && query.ContainsKey("code") ? query["code"] : null;
        }
        static string Authorize(Map auth, CancellationToken stop) {
            var listener=new TcpListener(IPAddress.Loopback,0);
            listener.ExclusiveAddressUse=true;
            listener.Start(4);
            try {
                var host=listener.LocalEndpoint.ToString();
                string state=Random(), verifier=Random();
                auth["redirect_uri"]="http://"+host+"/";
                auth["code_verifier"]=verifier;
                var query=new Map {{"client_id",auth["client_id"]},{"redirect_uri",auth["redirect_uri"]},
                    {"response_type","code"},{"scope",Scope},{"access_type","offline"},{"state",state},
                    {"prompt","select_account consent"},{"code_challenge_method","S256"}};
                using(var sha=SHA256.Create()) query["code_challenge"]=Safe(sha.ComputeHash(Encoding.ASCII.GetBytes(verifier)));
                Process.Start(new ProcessStartInfo("https://accounts.google.com/o/oauth2/v2/auth?"+Form(query)){UseShellExecute=true});
                var timer=Stopwatch.StartNew();
                while(timer.Elapsed.TotalMinutes<3) {
                    stop.ThrowIfCancellationRequested();
                    if(!listener.Pending()) { Thread.Sleep(100); continue; }
                    using(var socket=listener.AcceptTcpClient())
                    using(var stream=socket.GetStream()) {
                        stream.ReadTimeout=1500; stream.WriteTimeout=1500;
                        var buf=new byte[16384];
                        string header="";
                        try {
                            int size=0;
                            while(size<buf.Length && timer.Elapsed.TotalMinutes<3) {
                                stop.ThrowIfCancellationRequested();
                                int n=stream.Read(buf,size,buf.Length-size);
                                if(n==0) break;
                                size+=n;
                                header=Encoding.ASCII.GetString(buf,0,size);
                                if(header.Contains("\r\n\r\n")) break;
                            }
                            if(!header.Contains("\r\n\r\n")) continue;
                            string code=null;
                            SyncError rejection=null;
                            try { code=Callback(header.Substring(0,header.IndexOf("\r\n\r\n",StringComparison.Ordinal)),host,state); }
                            catch(SyncError e) { rejection=e; }
                            var reply=Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\n"+
                                (String.IsNullOrEmpty(code)?"Authorization incomplete. Return to Flow to cancel or retry.":"Return to Flow to check sync status."));
                            stream.Write(reply,0,reply.Length);
                            if(rejection!=null) throw rejection;
                            if(!String.IsNullOrEmpty(code)) return code;
                        } catch(IOException) {}
                    }
                }
                throw new SyncError("Authorization timed out. Try signing in again.");
            } finally { listener.Stop(); }
        }
        string token;
        readonly CancellationToken stop;
        internal GoogleDrive(CancellationToken stop) {
            this.stop=stop;
            // Legacy csc-built applications can otherwise negotiate only TLS 1.0.
            // Leave the operating system defaults intact on current frameworks.
            if((int)ServicePointManager.SecurityProtocol!=0)
                ServicePointManager.SecurityProtocol=SecurityProtocolType.Tls12;
        }
        internal string Stage="Desktop client";
        internal int LastStatus;
        // Google can echo private data. Only expose fixed descriptions.
        internal static string Failure(int status,string raw) {
            string kind="";
            try {
                var error=Bridge.Get(Read(raw),"error");
                kind=error as string ?? Bridge.Text(error,"status");
                var details=Bridge.Get(error,"errors") as object[];
                if(details!=null && details.Length>0) kind=Bridge.Text(details[0],"reason");
            } catch(Exception) {}
            switch(kind) {
                case "invalid_grant": return "invalid_grant. Authorization expired or revoked. Sign in again.";
                case "invalid_client": return "invalid_client. Verify the Desktop OAuth client.";
                case "redirect_uri_mismatch": return "redirect_uri_mismatch. Use the Desktop client.";
                case "access_denied": return "access_denied. Grant Drive app data access to continue.";
                case "accessNotConfigured": return "accessNotConfigured. Enable Drive API for this project.";
                case "insufficientPermissions": return "insufficientPermissions. Confirm Drive app data access.";
                case "rateLimitExceeded": case "userRateLimitExceeded": return "Rate limit exceeded. Try again later.";
                case "invalid_scope": return "invalid_scope. Check Drive app data access.";
            }
            if(status==401) return "Authentication failed. Reconnect the same account.";
            if(status==403) return "Access denied. Check Drive API, account and app permissions.";
            if(status==429 || status>=500) return "Service busy. Try again later.";
            return "Google request failed. Check the app configuration.";
        }
        Map Request(string url,string method="GET",string body=null,string type="application/json") {
            LastStatus=0;
            if(url.StartsWith(Api+"/drive/v3/about",StringComparison.Ordinal)) Stage="Drive about.get";
            else if(url.StartsWith(Api+"/drive/v3/files?",StringComparison.Ordinal)) Stage="Drive files.list";
            else if(url.StartsWith(Api+"/drive/v3/files/",StringComparison.Ordinal)) Stage="Drive files.get";
            else if(url.StartsWith(Api+"/upload/",StringComparison.Ordinal)) Stage="Drive upload";
            try { return Send(url,method,body,type); }
            catch(WebException ex) {
                stop.ThrowIfCancellationRequested();
                using(var res=ex.Response as HttpWebResponse) {
                    if(res==null) throw new SyncError(Stage+" failed before an HTTP response. Check network and TLS.");
                    LastStatus=(int)res.StatusCode;
                    string raw="";
                    try {
                        using(var reader=new StreamReader(res.GetResponseStream())) {
                            char[] chars=new char[16384];
                            raw=new string(chars,0,reader.ReadBlock(chars,0,chars.Length));
                        }
                    } catch(IOException) {}
                    throw new SyncError(Stage+" · HTTP "+LastStatus+" · "+Failure(LastStatus,raw));
                }
            }
            catch(InvalidDataException) { throw new SyncError(Stage+" · HTTP "+LastStatus+" · Invalid response."); }
        }
        Map Send(string url,string method,string body,string type) {
            stop.ThrowIfCancellationRequested();
            var request=(HttpWebRequest)WebRequest.Create(url);
            request.AllowAutoRedirect=false;
            request.Timeout=request.ReadWriteTimeout=25000;
            request.CachePolicy=new System.Net.Cache.RequestCachePolicy(System.Net.Cache.RequestCacheLevel.NoCacheNoStore);
            request.Method=method;
            if(token!=null && url.StartsWith(Api+"/",StringComparison.Ordinal)) request.Headers[HttpRequestHeader.Authorization]="Bearer "+token;
            using(stop.Register(request.Abort)) {
                if(body!=null) {
                    var bytes=Encoding.UTF8.GetBytes(body);
                    request.ContentType=type; request.ContentLength=bytes.Length;
                    using(var stream=request.GetRequestStream()) stream.Write(bytes,0,bytes.Length);
                }
                using(var response=(HttpWebResponse)request.GetResponse())
                using(var input=response.GetResponseStream())
                using(var result=new MemoryStream()) {
                    LastStatus=(int)response.StatusCode;
                    if(response.StatusCode!=HttpStatusCode.OK) throw new InvalidDataException();
                    byte[] block=new byte[8192];
                    int n;
                    while((n=input.Read(block,0,block.Length))>0) {
                        if(result.Length+n>1048576) throw new InvalidDataException();
                        result.Write(block,0,n);
                    }
                    return Read(new UTF8Encoding(false,true).GetString(result.ToArray()));
                }
            }
        }
        internal static Map Client(string path) {
            using(var file=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read))
            using(var reader=new StreamReader(file)) {
                if(file.Length>32768) throw new InvalidDataException();
                var config=(Map)Read(reader.ReadToEnd())["installed"];
                var id=Required(config,"client_id");
                if(!Regex.IsMatch(id,@"^[A-Za-z0-9_-]+\.apps\.googleusercontent\.com$")) throw new InvalidDataException();
                var client=new Map {{"client_id",id}};
                if(config.ContainsKey("client_secret")) client.Add("client_secret",Required(config,"client_secret"));
                return client;
            }
        }
        internal void Connect(Map credentials) {
            Stage="Browser authorization and loopback callback";
            LastStatus=0;
            var form=new Map {{"client_id",Required(credentials,"client_id")}};
            foreach(var key in new[]{"client_secret","refresh_token"})
                if(credentials.ContainsKey(key)) form.Add(key,Required(credentials,key));
            if(credentials.ContainsKey("refresh_token")) form["grant_type"]="refresh_token";
            else {
                form["grant_type"]="authorization_code";
                form["code"]=Authorize(form,stop);
            }
            Stage=credentials.ContainsKey("refresh_token") ? "Token refresh" : "Authorization code exchange";
            var result=Request("https://oauth2.googleapis.com/token","POST",Form(form),"application/x-www-form-urlencoded");
            token=CheckToken(result,credentials.ContainsKey("refresh_token"));
            if(result.ContainsKey("refresh_token")) credentials["refresh_token"]=Required(result,"refresh_token");
            Required(credentials,"refresh_token");
        }
        internal static string CheckToken(Map result,bool refresh) {
            if(!String.Equals(Required(result,"token_type"),"bearer",StringComparison.OrdinalIgnoreCase)
                || !(result["expires_in"] is int) || (int)result["expires_in"]<=0
                || ((!refresh||result.ContainsKey("scope")) && Required(result,"scope")!=Scope))
                throw new SyncError("Google did not grant the expected Drive app data access. Check the client project.");
            return Required(result,"access_token");
        }
        internal Map Account() {
            return (Map)Request(Api+"/drive/v3/about?fields=user(permissionId,emailAddress,photoLink)")["user"];
        }
        internal SortedDictionary<string,string> List() {
            var current = ListNamed(Name);
            if (current.Count==0 && ListNamed("flow-voice-preferences-v1.json").Count!=0)
                throw new SyncError("Older settings detected. Sync once on your Mac to migrate them before using Windows.");
            return current;
        }
        SortedDictionary<string,string> ListNamed(string name) {
            var url=Api+"/drive/v3/files?spaces=appDataFolder&pageSize=100&fields=incompleteSearch,nextPageToken,files(id,version)&q="+
                Uri.EscapeDataString("trashed = false and name = '"+name+"'");
            return Pages(page=>Request(url+(page==null?"":"&pageToken="+Uri.EscapeDataString(page))));
        }
        internal static SortedDictionary<string,string> Pages(Func<string,Map> fetch) {
            var versions=new SortedDictionary<string,string>(StringComparer.Ordinal);
            var visited=new HashSet<string>(StringComparer.Ordinal);
            string page=null;
            do {
                if(!visited.Add(page) || visited.Count>128) throw new SyncError("Drive files.list · invalid pagination.");
                var result=fetch(page);
                if(Object.Equals(Bridge.Get(result,"incompleteSearch"),true))
                    throw new SyncError("Drive search incomplete. Try again.");
                foreach(Map file in (object[])result["files"]) {
                    var id=Required(file,"id");
                    if(!Regex.IsMatch(id,@"^[A-Za-z0-9_-]{1,512}$") || versions.ContainsKey(id))
                        throw new SyncError("Drive files.list · duplicate or invalid file identity.");
                    versions.Add(id,Required(file,"version"));
                    if(versions.Count>64) throw new SyncError("Drive records exceed the Mac sync limit of 64.");
                }
                page=result.ContainsKey("nextPageToken") ? Required(result,"nextPageToken") : null;
                if(page!=null && page.Length>8192) throw new InvalidDataException();
            } while(page!=null);
            return versions;
        }
        internal string CheckConnection() {
            var versions=ListNamed(Name);
            int legacy=ListNamed("flow-voice-preferences-v1.json").Count;
            var records=versions.Keys.ToDictionary(k=>k,k=>Fetch(k));
            Stage="Mac v2 schema";
            string report=GoogleSync.Audit(records);
            if(!versions.SequenceEqual(ListNamed(Name))) throw new SyncError("Drive changed during inspection. Check again.");
            return report+" · Legacy files "+legacy;
        }
        internal Map Fetch(string id) { return Request(Api+"/drive/v3/files/"+id+"?alt=media"); }
        internal string Publish(string id,Map replica) {
            var data=Json(replica);
            if(Encoding.UTF8.GetByteCount(data)>1048576) throw new InvalidDataException();
            if(id!=null) return Required(Request(Api+"/upload/drive/v3/files/"+id+"?uploadType=media","PATCH",data),"id");
            string boundary=Guid.NewGuid().ToString("N");
            string part="--"+boundary+"\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n";
            var body=part+Json(new {name=Name,parents=new[]{"appDataFolder"}})+"\r\n"+part+data+"\r\n--"+boundary+"--\r\n";
            return Required(Request(Api+"/upload/drive/v3/files?uploadType=multipart", "POST",body,"multipart/related; boundary="+boundary),"id");
        }
    }
}
