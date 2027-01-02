using System;
using System.Linq;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;

namespace Flow {
    // Keep the denominator, sentence boundaries and normalization in step
    // with desktop/VoiceAccuracy.swift. Never concatenate the transcripts.
    internal sealed class AccuracyReading {
        internal static readonly string[] Sentences={
            "Could you review my changes before the meeting on Thursday?",
            "Please send the updated project plan to Maya this afternoon.",
            "The deployment finished early, so we can start testing the dashboard.",
            "I found a small issue in the latest version of the app.",
            "Let's check the calendar and pick a time for our next design review."
        };
        static string[] Words(string text) {
            return Regex.Split(text.ToLowerInvariant().Replace('’','\''),@"[^\p{L}\p{N}']+")
                .Select(word=>word.Trim('\'')).Where(word=>word.Length>0).ToArray();
        }
        static readonly string[][] Reference=Sentences.Select(Words).ToArray();
        internal static readonly int Count=Reference.Sum(s=>s.Length);
        internal int Index, Errors;
        internal int Pending=-1;
        internal bool Last { get { return Index==Sentences.Length-1; } }
        internal int Review(string text) {
            Pending=-1;
            var actual=Words(text);
            if(actual.Length==0) return Pending;
            var expected=Reference[Index];
            var d=Enumerable.Range(0,expected.Length+1).ToArray();
            foreach(var word in actual) {
                int diagonal=d[0]++;
                for(int i=1;i<d.Length;i++) {
                    int old=d[i];
                    d[i]=Math.Min(diagonal+(expected[i-1]==word?0:1),1+Math.Min(old,d[i-1]));
                    diagonal=old;
                }
            }
            return Pending=d[expected.Length];
        }
        internal int Accept(Action<int> save) {
            if(Pending<0) throw new InvalidOperationException();
            int total=Errors+Pending;
            int percent=Math.Max(0,(int)Math.Round(100*(1-(double)total/Count),MidpointRounding.AwayFromZero));
            if(Last) save(percent); // On failure retain the review for retry.
            Errors=total;
            Pending=-1;
            Index++;
            return percent;
        }
    }

    internal sealed class AccuracyWindow : Window {
        readonly AccuracyReading reading=new AccuracyReading();
        readonly Action<int> save;
        readonly TextBlock heading=Kit.Label("",18,true), sentence=Kit.Label("",21,true),
            status=Kit.Label("Read each sentence in English. Use Record and Stop instead of your dictation shortcut."),
            review=Kit.Label("");
        readonly Button record, accept, close;
        readonly DispatcherTimer deadline=new DispatcherTimer();
        Session capture;
        bool listening;
        int generation;
        internal AccuracyWindow(Action<int> save) {
            this.save=save;
            Title="Voice accuracy";
            Width=580; Height=490; MinWidth=420; MinHeight=320;
            WindowStartupLocation=WindowStartupLocation.CenterOwner;
            var body=new StackPanel {Margin=new Thickness(20)};
            Content=new ScrollViewer {Content=body,VerticalScrollBarVisibility=ScrollBarVisibility.Auto};
            body.Children.Add(heading);
            body.Children.Add(sentence);
            body.Children.Add(Kit.Label("Private capture stops after 30 seconds. Test audio and words stay out of History and usage. Only the saved percentage and timestamp sync when Google sync is enabled."));
            body.Children.Add(status);
            body.Children.Add(review);
            record=Kit.Btn("Record",Record,true);
            accept=Kit.Btn("Next sentence",Accept,true);
            close=Kit.Btn("Cancel",Close);
            close.IsCancel=true;
            body.Children.Add(Kit.Row(record,accept,close));
            deadline.Tick+=delegate { if(listening) Finish(); else Failed(); };
            Closed+=delegate { Cancel(); };
            Deactivated+=delegate { if(capture!=null) Failed(); };
            Ready();
        }
        void Ready() {
            heading.Text="Sentence "+(reading.Index+1)+" of "+AccuracyReading.Sentences.Length;
            sentence.Text=AccuracyReading.Sentences[reading.Index];
            review.Text="";
            record.Content="Record";
            record.IsEnabled=true;
            accept.Visibility=Visibility.Collapsed;
        }
        void Cancel() {
            generation++;
            deadline.Stop();
            listening=false;
            if(capture!=null) capture.Cancel();
            capture=null;
            review.Text="";
        }
        void Failed() {
            Cancel();
            Ready();
            status.Text="Recording stopped. Check the microphone and try this sentence again.";
        }
        void Timeout() {
            deadline.Stop();
            deadline.Interval=TimeSpan.FromSeconds(30);
            deadline.Start();
        }
        void Finish() {
            listening=false;
            record.IsEnabled=false;
            status.Text="Checking your words…";
            Timeout();
            capture.Finish();
        }
        void Record() {
            if(listening) { Finish(); return; }
            if(capture!=null) return;
            Ready();
            record.IsEnabled=false;
            status.Text="Starting microphone…";
            Voice.Stop();
            int stamp=++generation;
            Timeout();
            capture=Bridge.Run(new {op="record"},e=>{
                if(stamp!=generation) return;
                switch(Bridge.Text(e,"event")) {
                    case "recording":
                        listening=true;
                        Timeout();
                        record.IsEnabled=true;
                        record.Content="Stop";
                        status.Text="Listening…";
                        break;
                    case "transcribing":
                        listening=false;
                        record.IsEnabled=false;
                        status.Text="Checking your words…";
                        Timeout();
                        break;
                    case "transcript":
                        generation++;
                        deadline.Stop();
                        listening=false;
                        capture=null;
                        Ready();
                        string text=Bridge.Text(e,"text");
                        int errors=reading.Review(text);
                        if(errors<0) { status.Text="No words detected. Try again."; break; }
                        status.Text=errors==1 ? "1 word error" : errors+" word errors";
                        review.Text=text;
                        record.Content="Try again";
                        accept.Content=reading.Last ? "Save score" : "Next sentence";
                        accept.Visibility=Visibility.Visible;
                        break;
                    default: Failed(); break;
                }
            },reason=>{ if(stamp==generation) Failed(); });
        }
        void Accept() {
            if(capture!=null || reading.Pending<0) return;
            bool last=reading.Last;
            int percent;
            try { percent=reading.Accept(save); }
            catch(Exception) { status.Text="Could not save. Try again or close to discard."; return; }
            if(!last) { Ready(); status.Text="Record the next sentence."; return; }
            heading.Text="Reading complete";
            sentence.Text=percent+"%";
            status.Text=reading.Errors+" word errors across "+AccuracyReading.Count+" reference words.";
            review.Text="This score measures this reading only. Each added, missed or replaced word counts once.";
            accept.Visibility=record.Visibility=Visibility.Collapsed;
            close.Content="Done";
        }
    }
}
