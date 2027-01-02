using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Markup;
using Microsoft.Win32;

namespace Flow {
    public static partial class Kit {
        static bool UseDark() {
            if (SystemParameters.HighContrast) return false;
            if (IsFixture) return Environment.GetEnvironmentVariable("FLOW_FIXTURE_THEME")=="dark";
            var choice=Load("WorkspaceAppearance");
            if (choice=="dark" || choice=="light") return choice=="dark";
            return Object.Equals(Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "AppsUseLightTheme",1),0);
        }
        internal static readonly bool Dark=UseDark();
        internal static Brush Pair(string light,string dark) {
            var result=(Brush)new BrushConverter().ConvertFromString(Dark?dark:light);
            result.Freeze();
            return result;
        }
        internal static readonly Brush Paper=Pair("#FFFFFF","#171717");
        internal static readonly Brush Ink=Pair("#22212C","#F4F4F6");
        internal static readonly Brush Accent=Pair("#6050BF","#6552CA");
        internal static readonly Brush Muted=Pair("#615F6E","#BDBBC7");
        internal static readonly Brush Rail=Pair("#F6F6F9","#0C0C0D");
        internal static readonly Brush Edge=Pair("#E7E5EF","#38383C");
        internal static readonly Brush Selected=Pair("#E9E6FA","#302E40");
        internal static readonly Brush Highlight=Pair("#5444AC","#C4B8FF");
        static Brush ThemeBrush(string hex) {
            switch(hex) {
                case "#FFFFFF": return Paper;
                case "#202728": case "#22212C": case "#242133": case "#252331": return Ink;
                case "#575367": case "#5C596A": case "#616A6B": case "#656375": return Muted;
                case "#CFD6D6": case "#D5DADB": case "#E4E2EC": case "#E6E4EC": case "#E7E5EF": return Edge;
                case "#E9E5FF": case "#EAE6FA": case "#F0EBFD": case "#F0EDFD": return Selected;
                case "#F6F5FA": case "#F6F6F9": case "#FAFAFA": case "#F0F3F6": return Pair(hex,"#242426");
                case "#6654C8": case "#4F3DA6": return Highlight;
                case "#9E3339": return Pair(hex,"#FFB6B9");
                default: return Pair(hex,hex);
            }
        }
        // Only this compiled literal is parsed. Labels and provider data are content.
        const string ButtonStyle = @"
<Style xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='Button'>
 <Setter Property='HorizontalContentAlignment' Value='Center'/>
 <Setter Property='BorderThickness' Value='1'/>
 <Setter Property='Cursor' Value='Hand'/>
 <Setter Property='Template'>
  <Setter.Value>
   <ControlTemplate TargetType='Button'>
    <Border Name='frame' Background='{TemplateBinding Background}' BorderBrush='{TemplateBinding BorderBrush}'
        BorderThickness='{TemplateBinding BorderThickness}' CornerRadius='7' Padding='{TemplateBinding Padding}'>
     <ContentPresenter HorizontalAlignment='{TemplateBinding HorizontalContentAlignment}' VerticalAlignment='Center'/>
    </Border>
    <ControlTemplate.Triggers>
     <Trigger Property='IsMouseOver' Value='True'><Setter TargetName='frame' Property='BorderBrush' Value='#998BE0'/></Trigger>
     <Trigger Property='IsKeyboardFocused' Value='True'><Setter TargetName='frame' Property='BorderBrush' Value='#8976EB'/></Trigger>
     <Trigger Property='IsPressed' Value='True'><Setter TargetName='frame' Property='Opacity' Value='0.72'/></Trigger>
     <Trigger Property='IsEnabled' Value='False'><Setter TargetName='frame' Property='Opacity' Value='0.55'/></Trigger>
    </ControlTemplate.Triggers>
   </ControlTemplate>
  </Setter.Value>
 </Setter>
</Style>";
        internal static void Install(Application app) {
            if (SystemParameters.HighContrast) return;
            var window=new Style(typeof(Window));
            window.Setters.Add(new Setter(Control.BackgroundProperty,Paper));
            window.Setters.Add(new Setter(Control.ForegroundProperty,Ink));
            app.Resources.Add(typeof(Window),window);
            var style=(Style)XamlReader.Parse(ButtonStyle);
            style.Setters.Add(new Setter(Control.BackgroundProperty,Paper));
            style.Setters.Add(new Setter(Control.ForegroundProperty,Ink));
            style.Setters.Add(new Setter(Control.BorderBrushProperty,Edge));
            app.Resources.Add(typeof(Button),style);
            foreach(Type type in new[]{typeof(CheckBox),typeof(RadioButton),typeof(Label),typeof(Expander)}) {
                var text=new Style(type);
                text.Setters.Add(new Setter(Control.ForegroundProperty,Ink));
                app.Resources.Add(type,text);
            }
        }
    }
}
