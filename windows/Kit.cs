using System;
using System.Text;
using System.Security.Cryptography;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using Microsoft.Win32;

namespace Flow {
    public static partial class Kit {
        const string Preferences = @"HKEY_CURRENT_USER\Software\aihqapp\Flow Workspace";
        static bool IsFixture { get { return !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR")) || !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_ENGINE_DIR")); } }
        public static string Load(string key) {
            if (IsFixture) return "";
            try {
                byte[] data = Registry.GetValue(Preferences,key,null) as byte[];
                return data == null ? "" : Encoding.UTF8.GetString(ProtectedData.Unprotect(data,null,DataProtectionScope.CurrentUser));
            } catch (Exception) { return ""; }
        }
        public static void Save(string key,string value) {
            if (IsFixture) return;
            try {
                Registry.SetValue(Preferences,key,ProtectedData.Protect(Encoding.UTF8.GetBytes(value),null,DataProtectionScope.CurrentUser));
            } catch (Exception) { ShowError("Could not save this preference."); }
        }
        public static void ShowError(string message) { MessageBox.Show(message,"Flow",MessageBoxButton.OK,MessageBoxImage.Warning); }
        public static Brush Color(string hex) { return ThemeBrush(hex); }
        public static Button Btn(string label, Action click, bool primary=false) {
            var b = new Button { Content=label, Padding=new Thickness(10,5,10,5), Margin=new Thickness(3),
                Background=primary ? Accent : SecondaryButton, Foreground=primary ? Brushes.White : Color("#202728"),
                BorderBrush=primary ? Accent : Color("#D5DADB"), MinHeight=30 };
            b.Click += delegate { click(); };
            return b;
        }
        public static TextBlock Label(string text,double size=14,bool bold=false) {
            return new TextBlock { Text=text, FontSize=size, FontWeight=bold?FontWeights.SemiBold:FontWeights.Normal,
                Margin=new Thickness(4), VerticalAlignment=VerticalAlignment.Center, TextWrapping=TextWrapping.Wrap };
        }
        public static TextBox Field(string hint,bool multi=false) {
            var box = new TextBox { ToolTip=hint, Margin=new Thickness(3), Padding=new Thickness(7,5,7,5),
                Foreground=Ink,CaretBrush=Ink,BorderBrush=Color("#CFD6D6"), AcceptsReturn=multi, VerticalContentAlignment=multi?VerticalAlignment.Top:VerticalAlignment.Center,
                VerticalScrollBarVisibility=multi?ScrollBarVisibility.Auto:ScrollBarVisibility.Hidden,
                TextWrapping=multi?TextWrapping.Wrap:TextWrapping.NoWrap };
            Brush placeholder = new VisualBrush(new TextBlock {
                Text=hint, Foreground=Color("#616A6B"), Margin=new Thickness(9,6,5,5), Background=Paper
            }) { Stretch=Stretch.None, AlignmentX=AlignmentX.Left, AlignmentY=multi?AlignmentY.Top:AlignmentY.Center };
            Action update = delegate { box.Background=box.Text.Length==0 && !box.IsKeyboardFocused ? placeholder : Paper; };
            box.TextChanged += delegate { update(); };
            box.IsKeyboardFocusedChanged += delegate { update(); };
            update();
            AutomationProperties.SetName(box,hint);
            return box;
        }
        public static StackPanel Row(params UIElement[] children) {
            var panel = new StackPanel { Orientation=Orientation.Horizontal };
            foreach(var item in children) panel.Children.Add(item);
            return panel;
        }
    }
}
