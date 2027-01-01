using System;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Microsoft.Win32;

namespace Flow {
    // A local, edited PNG only. Re-encode pixels so no filename, EXIF, alternate
    // frame or trailing private data crosses the desktop protocol boundary.
    internal static class Annotation {
        internal static BitmapSource Read(Stream source) {
            if (source.Length < 24 || source.Length > 1048576) throw new InvalidDataException();
            var header = new BinaryReader(source).ReadBytes(24);
            if (header.Length != 24 || BitConverter.ToString(header,0,16) != "89-50-4E-47-0D-0A-1A-0A-00-00-00-0D-49-48-44-52")
                throw new InvalidDataException();
            uint width = Dimension(header,16), height = Dimension(header,20);
            if (width == 0 || height == 0 || width > 8192 || height > 8192 || (long)width * height > 12000000)
                throw new InvalidDataException();
            source.Position = 0;
            var decoder = new PngBitmapDecoder(source, BitmapCreateOptions.IgnoreColorProfile, BitmapCacheOption.OnLoad);
            if (decoder.Frames.Count != 1) throw new InvalidDataException();
            var frame = decoder.Frames[0];
            if (frame.PixelWidth != width || frame.PixelHeight != height) throw new InvalidDataException();
            var rgb = new FormatConvertedBitmap(frame, PixelFormats.Bgr24, null, 0);
            // Flatten transparency against white to avoid revealing hidden pixels.
            if (frame.Format != PixelFormats.Bgr24 && frame.Format != PixelFormats.Bgr32) {
                var visual = new DrawingVisual();
                var rect = new Rect(0,0,width,height);
                using (var dc = visual.RenderOpen()) {
                    dc.DrawRectangle(Brushes.White,null,rect);
                    dc.DrawImage(frame,rect);
                }
                var flat = new RenderTargetBitmap((int)width,(int)height,96,96,PixelFormats.Pbgra32);
                flat.Render(visual);
                rgb = new FormatConvertedBitmap(flat,PixelFormats.Bgr24,null,0);
            }
            rgb.Freeze();
            return rgb;
        }

        static uint Dimension(byte[] b,int offset) {
            return ((uint)b[offset]<<24) | ((uint)b[offset+1]<<16) | ((uint)b[offset+2]<<8) | b[offset+3];
        }

        internal static byte[] Encode(BitmapSource image) {
            var encoder = new PngBitmapEncoder();
            encoder.Frames.Add(BitmapFrame.Create(image,null,null,null));
            using(var buffer = new MemoryStream()) {
                encoder.Save(buffer);
                if(buffer.Length > 1048576) throw new InvalidDataException();
                return buffer.ToArray();
            }
        }

        public static string Review(Window host,string repo,string chat) {
            var picker = new OpenFileDialog { Title="Choose an edited PNG", Filter="Edited PNG|*.png", CheckFileExists=true };
            if(picker.ShowDialog(host)!=true) return null;
            try {
                var file = new FileInfo(picker.FileName);
                if(file.FullName.StartsWith(@"\\") || (file.Attributes & FileAttributes.ReparsePoint)!=0)
                    throw new InvalidDataException();
                BitmapSource image;
                using(var stream = file.OpenRead()) image=Read(stream);
                byte[] png=Encode(image);
                var dialog=new Window { Owner=host, Title="Review attachment", WindowStartupLocation=WindowStartupLocation.CenterOwner,
                    Width=Math.Min(760, SystemParameters.WorkArea.Width), Height=Math.Min(610,SystemParameters.WorkArea.Height) };
                var panel=new DockPanel { Margin=new Thickness(16) };
                var heading=Kit.Label("Codex · "+chat+"\n"+repo+"\nReview all visible content before sharing. Attach adds this image to your draft.",14,true);
                DockPanel.SetDock(heading,Dock.Top);
                panel.Children.Add(heading);
                var actions=Kit.Row(Kit.Btn("Cancel",()=>dialog.DialogResult=false),Kit.Btn("Attach to draft",()=>dialog.DialogResult=true,true));
                DockPanel.SetDock(actions,Dock.Bottom);
                panel.Children.Add(actions);
                panel.Children.Add(new Image { Source=image, Stretch=Stretch.Uniform });
                dialog.Content=panel;
                return dialog.ShowDialog()==true ? Convert.ToBase64String(png) : null;
            } catch (Exception) {
                Kit.ShowError("Choose a valid local edited PNG up to 1 MiB and 12 megapixels. The flattened copy must also fit in 1 MiB.");
                return null;
            }
        }
    }
}
