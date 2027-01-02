using System;
using System.IO;
using System.Net;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace Flow {
    internal sealed partial class GooglePane {
        readonly TextBlock identityLabel=HomePane.HomeText("",13);
        readonly Image avatarImage=new Image{Width=24,Height=24,Stretch=Stretch.UniformToFill};
        internal event Action<ImageSource> AvatarChanged;
        string verifiedEmail, verifiedLink, requestedLink;
        int photoGeneration;

        // Only a canonical public Google thumbnail. Never use the authenticated
        // Drive request helper, cookies, redirects, ambient credentials or disk cache.
        internal static bool AllowedPhoto(string value) {
            Uri uri;
            return value!=null && value.Length<=4096 &&
                Regex.IsMatch(value,@"\Ahttps://(?:[a-z0-9-]+\.)+googleusercontent\.com/[^\s\\#]+\z",
                    RegexOptions.IgnoreCase|RegexOptions.CultureInvariant,TimeSpan.FromMilliseconds(50)) &&
                Uri.TryCreate(value,UriKind.Absolute,out uri) && uri.UserInfo.Length==0 &&
                value.StartsWith("https://"+uri.Host+"/",StringComparison.OrdinalIgnoreCase);
        }
        static BitmapSource FetchPhoto(string url) {
            try {
                if(!AllowedPhoto(url)) return null;
                var request=(HttpWebRequest)WebRequest.Create(url);
                request.AllowAutoRedirect=false;
                request.UseDefaultCredentials=false;
                request.Credentials=null;
                request.CookieContainer=null;
                request.CachePolicy=new System.Net.Cache.RequestCachePolicy(System.Net.Cache.RequestCacheLevel.NoCacheNoStore);
                request.Timeout=request.ReadWriteTimeout=5000;
                const int max=256*1024;
                using(var response=(HttpWebResponse)request.GetResponse()) {
                    var type=response.ContentType.Split(';')[0].Trim();
                    if(response.StatusCode!=HttpStatusCode.OK || response.ContentLength>max ||
                        (type!="image/jpeg" && type!="image/png")) return null;
                    using(var input=response.GetResponseStream())
                    using(var memory=new MemoryStream()) {
                        var buffer=new byte[8192];
                        var timer=System.Diagnostics.Stopwatch.StartNew();
                        int count;
                        while((count=input.Read(buffer,0,buffer.Length))>0) {
                            if(memory.Length+count>max || timer.ElapsedMilliseconds>5000) return null;
                            memory.Write(buffer,0,count);
                        }
                        memory.Position=0;
                        BitmapDecoder decoder=type=="image/png"
                            ?(BitmapDecoder)new PngBitmapDecoder(memory,BitmapCreateOptions.DelayCreation,BitmapCacheOption.None)
                            :new JpegBitmapDecoder(memory,BitmapCreateOptions.DelayCreation,BitmapCacheOption.None);
                        var source=decoder.Frames[0];
                        if(source.PixelWidth>1024 || source.PixelHeight>1024) return null;
                        var result=new WriteableBitmap(source);
                        result.Freeze();
                        return result;
                    }
                }
            } catch(Exception) { return null; }
        }
        void SetAvatar(ImageSource image) {
            avatarImage.Source=image;
            avatarImage.Visibility=image==null?Visibility.Collapsed:Visibility.Visible;
            if(AvatarChanged!=null) AvatarChanged(image);
        }
        void ClearIdentity() {
            ++photoGeneration;
            requestedLink=verifiedEmail=verifiedLink=null;
            identityLabel.Text="";
            SetAvatar(null);
        }
        async void PresentIdentity() {
            if(closing || isolated || !linked || verified==null) { ClearIdentity();return; }
            identityLabel.Text=verifiedEmail??"";
            if(requestedLink==verifiedLink) return;
            int stamp=++photoGeneration;
            string url=requestedLink=verifiedLink;
            SetAvatar(null);
            if(String.IsNullOrEmpty(url)) return;
            var result=await Task.Run(()=>FetchPhoto(url));
            if(!closing && linked && stamp==photoGeneration) SetAvatar(result);
        }
    }
}
