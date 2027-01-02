using System;
using System.Text;
using System.Windows;
using System.Windows.Controls;

namespace Flow {
    // Drive prompts are untrusted. Review both inputs and the destination
    // before sending. A preview never changes another application.
    internal static class TransformPreview {
        internal static void Show(Window owner,string instructions,string draft=null) {
            var panel=new StackPanel { Margin=new Thickness(18) };
            var window=new Window { Title="Transform preview", Owner=owner,
                Width=600,Height=640,MinWidth=420,MinHeight=360,
                WindowStartupLocation=WindowStartupLocation.CenterOwner,
                Content=new ScrollViewer {Content=panel,VerticalScrollBarVisibility=ScrollBarVisibility.Auto} };
            var prompt=Kit.Field("Instructions",true);
            prompt.Text=instructions; prompt.Height=88;
            var input=Kit.Field("Text to transform",true); input.Height=110;
            if (draft != null) input.Text = draft;
            var output=Kit.Field("Transform result",true); output.Height=130; output.IsReadOnly=true;
            var status=Kit.Label("Checking the selected AI provider…");
            string provider=null;
            Session task=null;
            int generation=0;
            var run=Kit.Btn("Send for preview",delegate {},true);
            var stop=Kit.Btn("Stop",delegate {
                generation++;
                if(task!=null) task.Cancel();
                task=null;
                output.Clear();
                input.IsReadOnly=prompt.IsReadOnly=false;
                run.IsEnabled=provider!=null;
                status.Text="Stopped";
            });
            run.IsEnabled=false;
            run.Click+=delegate {
                if(task!=null || provider==null) return;
                if(String.IsNullOrWhiteSpace(input.Text)||String.IsNullOrWhiteSpace(prompt.Text)||
                    Encoding.UTF8.GetByteCount(input.Text)>49152 || Encoding.UTF8.GetByteCount(prompt.Text)>8192) {
                    status.Text="Enter instructions up to 8 KB and text up to 48 KB."; return;
                }
                int request=++generation;
                run.IsEnabled=false;
                input.IsReadOnly=prompt.IsReadOnly=true;
                output.Clear();
                status.Text="Preparing preview…";
                task=Bridge.Run(new {op="rewrite",provider,prompt=prompt.Text,text=input.Text},item=>{
                    if(request==generation && Bridge.Text(item,"event")=="preview") output.Text=Bridge.Text(item,"text");
                },error=>{
                    if(request!=generation) return;
                    task=null;
                    input.IsReadOnly=prompt.IsReadOnly=false;
                    run.IsEnabled=true;
                    status.Text=output.Text.Length==0 ? "Preview unavailable. Check the selected provider." : "Preview ready. Select text to copy.";
                },true);
            };
            panel.Children.Add(Kit.Label("Review the instructions and text",18,true));
            panel.Children.Add(Kit.Label("Both fields will be sent to the named AI provider. Remove private information first. Provider charges may apply."));
            panel.Children.Add(prompt); panel.Children.Add(input);
            panel.Children.Add(Kit.Row(run,stop,Kit.Btn("Close",window.Close)));
            panel.Children.Add(status); panel.Children.Add(output);
            window.Closed+=delegate { generation++; if(task!=null) task.Cancel(); };
            window.Loaded+=delegate {
                status.Text="Choose a supported AI provider in Ask.";
                task=Bridge.Run(new {op="providers"},data=>{
                    if(generation!=0) return;
                    var providers=Bridge.Get(data,"providers") as object[];
                    if(providers==null) return;
                    foreach(var choice in providers) {
                        if(Bridge.Text(choice,"id")!=Bridge.Text(data,"selected") ||
                           !true.Equals(Bridge.Get(choice,"installed")) || !true.Equals(Bridge.Get(choice,"rewrite"))) continue;
                        provider=Bridge.Text(choice,"id");
                        run.Content="Send to "+Bridge.Text(choice,"label");
                        status.Text="Ready to preview.";
                    }
                },error=>{
                    if(generation!=0) return;
                    task=null;
                    run.IsEnabled=provider!=null;
                },true);
            };
            window.ShowDialog();
        }
    }
}
