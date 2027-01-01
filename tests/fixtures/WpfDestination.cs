using System;
using System.IO;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Threading;

class Fixture {
    [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool AllowSetForegroundWindow(int pid);
    [STAThread] public static void Main() {
        var root=AppDomain.CurrentDomain.BaseDirectory;
        var log=Path.Combine(root,"Message.txt");
        var window=new Window{Title="Flow WPF destination", Width=490,Height=370};
        window.Activated += delegate { if (!File.Exists(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"running"))) AllowSetForegroundWindow(int.Parse(Environment.GetEnvironmentVariable("FLOW_TEST_PID"))); };
        var content=new StackPanel {Margin=new Thickness(14)};
        var field=new TextBox{Text="Unchanged",FontSize=18};
        AutomationProperties.SetName(field,"Message");
        content.Children.Add(new TextBlock{Text="Message"});
        content.Children.Add(field);
        var check=new CheckBox {Content="Reviewed"};
        content.Children.Add(check);
        var tabs=new TabControl();
        tabs.Items.Add(new TabItem{Header="Basic"});
        tabs.Items.Add(new TabItem{Header="More"});
        content.Children.Add(tabs);
        var choices=new ComboBox{ItemsSource=new[]{"Blue","Red"},SelectedIndex=0};
        AutomationProperties.SetName(choices,"Colour");
        content.Children.Add(choices);
        window.Content=content;
        window.Activated += delegate {
            if (File.Exists(Path.Combine(root,"delay"))) {
                File.WriteAllText(Path.Combine(root,"blocked"),"yes");
                System.Threading.Thread.Sleep(1800);
            }
        };
        File.WriteAllText(log,field.Text);
        field.TextChanged+=delegate{File.AppendAllText(log,"|"+field.Text);};
        var timer=new DispatcherTimer{ Interval=TimeSpan.FromMilliseconds(100)};
        timer.Tick+=delegate{if(File.Exists(Path.Combine(root,"change"))){ timer.Stop();field.Text="Changed externally";}};
        timer.Start();
        new Application().Run(window);
    }
}
