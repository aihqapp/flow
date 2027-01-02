using System;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Markup;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed class WritingPane : UserControl {
        const string EnabledKey="labs.dictation_style";
        const string ChoiceKey="labs.dictation_style_choice";
        const string DefaultMode="dictation_processing.default_mode";
        const string RulesKey="dictation_processing.modes";
        const string RulesEditorKey="labs.modes_editor";
        const string Example="Um, review the draft. Then send it.";
        static readonly string[] Styles={"Polished","Casual","Notes","Verbatim"};
        static readonly string[] Samples={
            "Review the draft. Then send it.", "review the draft. then send it",
            "- Review the draft\n- Send it", Example
        };

        readonly StackPanel rules=new StackPanel(), details=new StackPanel(), settings=new StackPanel();
        readonly TextBlock status=HomePane.HomeText("",13);
        readonly CheckBox enabled=ModeSwitch(), rulesEnabled=ModeSwitch();
        readonly DockPanel ruleSetting=new DockPanel();
        readonly Button add;
        readonly Button output=Kit.Btn("Preview output",()=>Workspace.ShowVoicePane("output"));
        readonly Border columnDivider=new Border {Width=1,Background=Kit.Edge,HorizontalAlignment=HorizontalAlignment.Right};
        readonly TextBlock sample=HomePane.HomeText("English example   “"+Example+"”",13);
        readonly Grid columns=new Grid();
        readonly UniformGrid presets=new UniformGrid {Columns=2, Margin=new Thickness(-4,0,-4,0)};
        readonly RadioButton[] choices=new RadioButton[Styles.Length];
        readonly Border[] tiles=new Border[Styles.Length];
        readonly TextBlock[] checks=new TextBlock[Styles.Length];
        Map report, selected;
        bool busy,rendering;
        string problem="";
        const string SwitchTemplate=@"
<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='CheckBox'>
 <Border Name='track' Width='25' Height='17' CornerRadius='5'
         Background='{TemplateBinding Background}' BorderBrush='{TemplateBinding BorderBrush}' BorderThickness='1'>
  <Border Name='thumb' Width='11' Height='11' CornerRadius='2'
          Margin='2,0' HorizontalAlignment='Left' VerticalAlignment='Center' Background='White'/>
 </Border>
 <ControlTemplate.Triggers>
  <Trigger Property='IsChecked' Value='True'>
   <Setter TargetName='track' Property='Background' Value='{Binding Foreground, RelativeSource={RelativeSource TemplatedParent}}'/>
   <Setter TargetName='thumb' Property='HorizontalAlignment' Value='Right'/>
  </Trigger>
  <Trigger Property='IsMouseOver' Value='True'>
   <Setter TargetName='track' Property='BorderBrush' Value='{Binding Foreground, RelativeSource={RelativeSource TemplatedParent}}'/>
  </Trigger>
  <Trigger Property='IsKeyboardFocused' Value='True'>
   <Setter TargetName='track' Property='BorderBrush' Value='White'/>
   <Setter TargetName='track' Property='BorderThickness' Value='2'/>
  </Trigger>
  <Trigger Property='IsEnabled' Value='False'>
   <Setter TargetName='track' Property='Opacity' Value='.45'/>
  </Trigger>
 </ControlTemplate.Triggers>
</ControlTemplate>";

        static CheckBox ModeSwitch() {
            var toggle=new CheckBox {VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(8,0,0,0)};
            if(!SystemParameters.HighContrast) {
                toggle.Template=(ControlTemplate)XamlReader.Parse(SwitchTemplate);
                toggle.Background=Kit.Pair("#777580","#69686D");
                toggle.BorderBrush=Kit.Pair("#6D6A76","#9C9BA1");
                toggle.Foreground=Kit.Accent;
                toggle.Cursor=System.Windows.Input.Cursors.Hand;
            }
            return toggle;
        }

        const string PresetTemplate=@"
<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='RadioButton'>
 <Border Name='hitArea' Background='Transparent' BorderBrush='Transparent' BorderThickness='1'
         CornerRadius='7' Padding='{TemplateBinding Padding}'>
  <ContentPresenter VerticalAlignment='Top'/>
 </Border>
 <ControlTemplate.Triggers>
  <Trigger Property='IsMouseOver' Value='True'>
   <Setter TargetName='hitArea' Property='BorderBrush' Value='{Binding Foreground, RelativeSource={RelativeSource TemplatedParent}}'/>
  </Trigger>
  <Trigger Property='IsKeyboardFocused' Value='True'>
   <Setter TargetName='hitArea' Property='BorderBrush' Value='{Binding Foreground, RelativeSource={RelativeSource TemplatedParent}}'/>
  </Trigger>
 </ControlTemplate.Triggers>
</ControlTemplate>";

        internal WritingPane() {
            var page=new StackPanel {Margin=new Thickness(16,10,16,25)};
            Content=new ScrollViewer {
                Content=page, VerticalScrollBarVisibility=ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled
            };
            var header=new DockPanel();
            add=Kit.Btn("Add app or website rule",OpenRules);
            add.Margin=new Thickness(8,0,0,0);
            DockPanel.SetDock(add,Dock.Right);
            header.Children.Add(add);
            header.Children.Add(HomePane.Heading("Writing styles",22));
            page.Children.Add(header);
            page.Children.Add(new Border {Height=1,Background=Kit.Edge,Margin=new Thickness(0,12,0,10)});

            columns.ColumnDefinitions.Add(new ColumnDefinition());
            columns.ColumnDefinitions.Add(new ColumnDefinition());
            columns.RowDefinitions.Add(new RowDefinition {Height=GridLength.Auto});
            columns.RowDefinitions.Add(new RowDefinition {Height=GridLength.Auto});
            columns.Children.Add(rules);
            columns.Children.Add(details);
            columns.Children.Add(columnDivider);
            columns.SizeChanged+=delegate { ArrangeColumns(); };
            ArrangeColumns();
            page.Children.Add(columns);

            var control=new DockPanel();
            AutomationProperties.SetName(enabled,"Default style");
            enabled.Checked+=delegate { if(!rendering) Change(EnabledKey,true); };
            enabled.Unchecked+=delegate { if(!rendering) Change(EnabledKey,false); };
            DockPanel.SetDock(enabled,Dock.Right);
            control.Children.Add(enabled);
            var text=new StackPanel();
            text.Children.Add(HomePane.Heading("Default style",15));
            text.Children.Add(HomePane.HomeText("Format dictations on this PC when no app or website style applies.",13));
            control.Children.Add(text);
            settings.Children.Add(HomePane.Card(control,new Thickness(16,12,16,12)));

            sample.Margin=new Thickness(0,10,0,7);
            settings.Children.Add(sample);
            for(int index=0;index<Styles.Length;index++) AddPreset(index);
            settings.Children.Add(presets);
            ruleSetting.Margin=new Thickness(16,30,16,33);
            AutomationProperties.SetName(rulesEnabled,"App and website rules");
            rulesEnabled.Checked+=delegate { if(!rendering) Change(RulesEditorKey,true); };
            rulesEnabled.Unchecked+=delegate { if(!rendering) Change(RulesEditorKey,false); };
            DockPanel.SetDock(rulesEnabled,Dock.Right);
            ruleSetting.Children.Add(rulesEnabled);
            ruleSetting.Children.Add(new StackPanel {Children={
                HomePane.Heading("App and website rules",15),
                HomePane.HomeText("Choose different styles, corrections and rewrites for individual apps or websites.",13)
            }});
            settings.Children.Add(ruleSetting);
            output.Margin=new Thickness(0);
            output.FontWeight=FontWeights.SemiBold;
            settings.Children.Add(output);
            status.Margin=new Thickness(0,8,0,8);
            Loaded+=delegate { Change(null,null); };
            Render();
        }

        void OpenRules() {
            if(Object.Equals(Bridge.Get(Setting(RulesEditorKey),"value"),true)) {
                Workspace.ShowVoicePane("modes");
            } else if(MessageBox.Show(Window.GetWindow(this),
                "Turn on Modes editor in Labs to edit app and website rules. Open Labs?",
                "Writing styles",MessageBoxButton.YesNo,MessageBoxImage.Information,MessageBoxResult.No)==MessageBoxResult.Yes)
                Workspace.ShowVoicePane("labs");
        }

        void ArrangeColumns() {
            bool split=rules.Visibility==Visibility.Visible && columns.ActualWidth>=520;
            columns.ColumnDefinitions[0].Width=split ? new GridLength(224) : new GridLength(1,GridUnitType.Star);
            columns.ColumnDefinitions[1].Width=split ? new GridLength(1,GridUnitType.Star) : new GridLength(0);
            rules.Margin=split ? new Thickness(0,0,16,0) : new Thickness(0,0,0,12);
            details.Margin=split ? new Thickness(16,0,0,0) : new Thickness(0);
            columnDivider.Visibility=split ? Visibility.Visible : Visibility.Collapsed;
            Grid.SetColumn(details,split ? 1 : 0);
            Grid.SetRow(details,split ? 0 : 1);
        }

        void AddPreset(int index) {
            string name=Styles[index];
            var title=new DockPanel();
            checks[index]=HomePane.HomeText("✓");
            checks[index].Foreground=Kit.Highlight;
            DockPanel.SetDock(checks[index],Dock.Right);
            title.Children.Add(checks[index]);
            title.Children.Add(HomePane.Heading(name,15));
            var text=new StackPanel();
            text.Children.Add(title);
            var sample=HomePane.HomeText(Samples[index],13);
            sample.Margin=new Thickness(0,5,0,0);
            text.Children.Add(sample);
            var radio=new RadioButton {
                GroupName="FlowDefaultWritingStyle", Content=text,
                HorizontalContentAlignment=HorizontalAlignment.Stretch,
                VerticalContentAlignment=VerticalAlignment.Top,
                Padding=new Thickness(12,11,12,11),
                Foreground=Kit.Highlight,
                Template=(ControlTemplate)XamlReader.Parse(PresetTemplate)
            };
            AutomationProperties.SetName(radio,name);
            AutomationProperties.SetHelpText(radio,Samples[index]);
            radio.Checked+=delegate { if(!rendering) Change(ChoiceKey,name.ToLowerInvariant()); };
            choices[index]=radio;
            tiles[index]=HomePane.Card(radio,new Thickness(0));
            tiles[index].Margin=new Thickness(4);
            tiles[index].MinHeight=73;
            presets.Children.Add(tiles[index]);
        }

        Map Setting(string key) {
            var items=Bridge.Get(report,"settings") as object[] ?? new object[0];
            return items.OfType<Map>().FirstOrDefault(item=>Bridge.Text(item,"key")==key);
        }

        static bool CanWrite(Map item) {
            return Object.Equals(Bridge.Get(item,"writable"),true) && !Object.Equals(Bridge.Get(item,"available"),false);
        }

        async void Change(string key,object value) {
            if(busy) return;
            busy=true;
            problem="";
            Render();
            try {
                if(!String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR"))
                    && String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_ENGINE_DIR"))) {
                    problem="Writing style settings are unavailable in isolated test profiles.";
                    return;
                }
                report=await Task.Run(()=>{
                    if(key!=null) GoogleSync.Settings(new Map {{key,value}});
                    return GoogleSync.Settings();
                });
            } catch(Exception) {
                report=null;
                problem=key==null ? "Start Flow Voice to load your writing styles."
                    : "Could not update the setting. Reopen Writing styles after checking Flow Voice.";
            } finally {
                busy=false;
                Render();
            }
        }

        static string StyleName(string choice) {
            return Styles.FirstOrDefault(style=>String.Equals(style,choice,StringComparison.OrdinalIgnoreCase)) ?? "";
        }

        void Render() {
            rendering=true;
            try { RenderReport(); } finally { rendering=false; }
        }

        void RenderReport() {
            var styleFlag=Setting(EnabledKey);
            var styleChoice=Setting(ChoiceKey);
            var global=Bridge.Get(Setting(DefaultMode),"value") as Map;
            var ruleList=Bridge.Get(Setting(RulesKey),"value") as object[] ?? new object[0];
            if(selected!=null)
                selected=ruleList.OfType<Map>().FirstOrDefault(rule=>Bridge.Text(rule,"name")==Bridge.Text(selected,"name"));
            bool on=Object.Equals(Bridge.Get(styleFlag,"value"),true);
            var rulesFlag=Setting(RulesEditorKey);
            bool editorOn=Object.Equals(Bridge.Get(rulesFlag,"value"),true);
            bool compactSettings=report!=null && !on && !editorOn && ruleList.Length==0;
            rules.Visibility=compactSettings ? Visibility.Collapsed : Visibility.Visible;
            add.Visibility=compactSettings ? Visibility.Collapsed : Visibility.Visible;
            sample.Visibility=presets.Visibility=compactSettings ? Visibility.Collapsed : Visibility.Visible;
            ruleSetting.Visibility=output.Visibility=compactSettings ? Visibility.Visible : Visibility.Collapsed;
            rulesEnabled.IsChecked=editorOn;
            rulesEnabled.IsEnabled=!busy && CanWrite(rulesFlag);
            ArrangeColumns();
            string fallback=StyleName(Bridge.Text(styleChoice,"value"));
            string overrideStyle=StyleName(Bridge.Text(global,"flow_style"));
            string effective=overrideStyle.Length==0 ? fallback : overrideStyle;

            enabled.IsEnabled=!busy && CanWrite(styleFlag);
            enabled.IsChecked=on;
            for(int i=0;i<choices.Length;i++) {
                bool active=on && Styles[i]==effective;
                choices[i].IsChecked=active;
                choices[i].IsEnabled=on && !busy && overrideStyle.Length==0 && CanWrite(styleChoice);
                tiles[i].BorderBrush=active ? Kit.Highlight : Kit.Color("#E4E2EC");
                tiles[i].Background=active ? Kit.Selected : Kit.Pair("#FAFAFB","#1C1C1C");
                checks[i].Visibility=active ? Visibility.Visible : Visibility.Collapsed;
            }

            rules.Children.Clear();
            AddRule("Default",on && effective.Length>0 ? effective : "",null);
            foreach(var rule in ruleList.OfType<Map>()) {
                string style=StyleName(Bridge.Text(rule,"flow_style"));
                string scope=String.Join(", ",Values(rule,"applications").Concat(Values(rule,"browser_hosts")));
                string summary=on ? (style.Length==0 ? effective : style) : "";
                if(scope.Length>0) summary=summary.Length>0 ? summary+" · "+scope : scope;
                AddRule(Bridge.Text(rule,"name"),summary,rule);
            }

            details.Children.Clear();
            if(selected==null) {
                details.Children.Add(settings);
                status.Text=busy ? "Updating writing styles…" : problem.Length>0 ? problem
                    : overrideStyle.Length>0 ? "This device has an explicit default-mode style. Manage it in the Flow Voice rules editor." : "";
            } else {
                details.Children.Add(HomePane.Heading(Bridge.Text(selected,"name"),20));
                string style=StyleName(Bridge.Text(selected,"flow_style"));
                string summary=!on ? "Default style is off." : style.Length>0 ? "Style · "+style : "Uses Default · "+effective;
                var ruleSummary=HomePane.HomeText(summary,13);
                ruleSummary.Margin=new Thickness(0,5,0,7);
                details.Children.Add(ruleSummary);
                status.Text="";
            }
            if(status.Text.Length>0) details.Children.Add(status);
            var mode=selected ?? global;
            if(!compactSettings && (mode!=null || on)) ShowMode(mode);
            if(selected!=null || overrideStyle.Length>0)
                details.Children.Add(Kit.Btn("Open rules editor",OpenRules));
        }

        void AddRule(string name,string summary,Map rule) {
            var item=Kit.Btn(name,()=>{
                selected=rule;
                Render();
            });
            var text=new StackPanel();
            text.Children.Add(HomePane.Heading(name,15));
            if(summary.Length>0) text.Children.Add(HomePane.HomeText(summary,12));
            item.Content=text;
            item.HorizontalContentAlignment=HorizontalAlignment.Left;
            item.Background=Object.ReferenceEquals(selected,rule) ? Kit.Selected : Kit.Paper;
            item.Margin=new Thickness(0,0,0,5);
            item.Padding=new Thickness(12,9,9,9);
            AutomationProperties.SetName(item,name);
            rules.Children.Add(item);
        }

        static string[] Values(Map row,string field) {
            var values=Bridge.Get(row,field) as object[];
            return values==null ? new string[0] : values.OfType<string>().ToArray();
        }

        void ShowMode(Map mode) {
            var corrections=Bridge.Get(mode,"replacements") as object[] ?? new object[0];
            Section("Corrections",corrections.OfType<Map>().Select(row=>
                Bridge.Text(row,"matched_phrase")+" → "+Bridge.Text(row,"output")).ToArray(),
                "No corrections in this mode.");
            bool rewrites=Object.Equals(Bridge.Get(Bridge.Get(mode,"post_processing"),"enabled"),true);
            Section("Processing",new[]{rewrites ? "Rewrite enabled" : "Rewrite off"},"");
            var transformations=Values(mode,"transformations")
                .Select(value=>value.Replace('-',' ')).ToArray();
            Section("Transformations",transformations,"No transformations in this mode.");
        }

        void Section(string title,string[] lines,string empty) {
            var heading=HomePane.Heading(title,15);
            heading.Margin=new Thickness(16,20,0,8);
            details.Children.Add(heading);
            var body=new StackPanel();
            foreach(string line in lines.Length==0 ? new[]{empty} : lines) {
                var item=HomePane.HomeText(line,13);
                item.Margin=new Thickness(0,2,0,2);
                body.Children.Add(item);
            }
            details.Children.Add(HomePane.Card(body,new Thickness(12,8,12,8)));
        }
    }
}
