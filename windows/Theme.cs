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
        internal static readonly Brush Accent=Pair("#5542D7","#6351DC");
        internal static readonly Brush Muted=Pair("#616168","#B3B3B8");
        internal static readonly Brush Rail=Pair("#FAFAFA","#090909");
        internal static readonly Brush Edge=Pair("#E7E7EA","#2B2B2C");
        internal static readonly Brush Selected=Pair("#E9E6FA","#302E40");
        internal static readonly Brush Highlight=Pair("#5444AC","#C4B8FF");
        internal static readonly Brush RowSelection=Pair("#E6E6E7","#222222");
        internal static readonly Brush SecondaryButton=Pair("#F4F4F5","#252525");
        internal static readonly Brush Subtle=Pair("#F8F8F9","#1C1C1D");
        static Brush ThemeBrush(string hex) {
            switch(hex) {
                case "#FFFFFF": return Paper;
                case "#202728": case "#22212C": case "#242133": case "#252331": return Ink;
                case "#575367": case "#5C596A": case "#616A6B": case "#656375": return Muted;
                case "#CFD6D6": case "#D5DADB": case "#E4E2EC": case "#E6E4EC": case "#E7E5EF": return Edge;
                case "#E9E5FF": case "#EAE6FA": case "#F0EBFD": case "#F0EDFD": return Selected;
                case "#F6F5FA": case "#F6F6F9": case "#FAFAFA": case "#F0F3F6": return Pair(hex,"#202020");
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
        const string ScrollStyle = @"
<Style xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'
       xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='ScrollBar'>
 <Style.Triggers>
  <Trigger Property='Orientation' Value='Vertical'>
   <Setter Property='Width' Value='12'/>
   <Setter Property='Template'>
    <Setter.Value>
     <ControlTemplate TargetType='ScrollBar'>
      <Track Name='PART_Track' Orientation='Vertical' IsDirectionReversed='True'>
       <Track.DecreaseRepeatButton>
        <RepeatButton Command='ScrollBar.PageUpCommand' Focusable='False' Opacity='0'/>
       </Track.DecreaseRepeatButton>
       <Track.Thumb>
        <Thumb MinHeight='18' Background='#887F7D89'>
         <Thumb.Template>
          <ControlTemplate TargetType='Thumb'>
           <Border Margin='3,2' Background='{TemplateBinding Background}' CornerRadius='4'/>
           <ControlTemplate.Triggers>
            <Trigger Property='IsMouseOver' Value='True'><Setter Property='Background' Value='#A58E8B9D'/></Trigger>
           </ControlTemplate.Triggers>
          </ControlTemplate>
         </Thumb.Template>
        </Thumb>
       </Track.Thumb>
       <Track.IncreaseRepeatButton>
        <RepeatButton Command='ScrollBar.PageDownCommand' Focusable='False' Opacity='0'/>
       </Track.IncreaseRepeatButton>
      </Track>
     </ControlTemplate>
    </Setter.Value>
   </Setter>
  </Trigger>
 </Style.Triggers>
</Style>";
        internal static void Install(Application app) {
            if (SystemParameters.HighContrast) return;
            app.Resources.Add(typeof(System.Windows.Controls.Primitives.ScrollBar),XamlReader.Parse(ScrollStyle));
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
