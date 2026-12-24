using System;
using System.Collections.Generic;
using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using PerfBar.Metrics;
using PerfBar.Native;

namespace PerfBar
{
    /// <summary>
    /// <c>PerfBar.exe --shots folder</c>: draws the bar and every settings tab to PNG files with made-up readings, for the
    /// README. Nothing of this PC (names, numbers, screens' content) is in the pictures.
    /// </summary>
    internal static class Shots
    {
        private sealed class Demo : Ui.ISettingsHost
        {
            public Settings Settings { get; set; }
            public Snapshot Last { get; set; }
            public IReadOnlyList<GpuAdapter> Gpus { get; set; }
            public void Apply() { }
            public void SetAutostart(bool on) { }
            public void PreviewGlow() { }
            public void Quit() { }
        }

        public static void Render(string folder)
        {
            Directory.CreateDirectory(folder);
            var set = Settings.Fresh();
            set.StartWithWindows = true;
            var snap = Sample();
            var mon = new MonitorInfo { X = 0, Y = 0, W = 2560, H = 1440, WorkBottom = 1400, Dpi = 96, Device = @"\\.\DISPLAY1", Primary = true };

            foreach (var theme in Theme.All)
            {
                set.Theme = theme.Name;
                set.OpacityPct = 90;
                Save(new BarWindow(mon, set, snap).Preview(), Path.Combine(folder, "bar-" + theme.Name.ToLowerInvariant() + ".png"), 0, 0);
            }
            set.Theme = "Dark";

            // a bar with some of the added items
            var extras = Settings.Fresh();
            extras.OpacityPct = 90;
            var list = new List<ItemConfig>();
            foreach (var t in new[] { "clock", "hijri", "weather", "btc", "gputemp", "ping", "uptime", "countdown" })
                list.Add(new ItemConfig { Id = t, Type = t });
            extras.Items = list.ToArray();
            var full = Sample();
            string[] values = { "14:52", "22 Rajab 1448", "17° Oujda", "$98,400", "41° · 36°", "24 ms", "3d 6h", "12d 4h" };
            for (int i = 0; i < values.Length; i++) full.Extra.Text[list[i].Id] = values[i];
            Save(new BarWindow(mon, extras, full).Preview(), Path.Combine(folder, "bar-items.png"), 0, 0);

            // the prayer glow on a dark screen
            var small = new MonitorInfo { W = 1280, H = 720, Dpi = 96, Device = mon.Device };
            var glow = new GlowWindow(small, snap.Prayer, 60).Preview();
            var scene = new System.Windows.Controls.Grid { Background = Theme.Hex("#0d1018"), Width = 1280, Height = 720 };
            scene.Children.Add(glow);
            Save(scene, Path.Combine(folder, "prayer-glow.png"), 1280, 720);

            var gpus = new List<GpuAdapter> { new GpuAdapter { Name = "NVIDIA GeForce RTX 5060 Ti" }, new GpuAdapter { Name = "NVIDIA GeForce RTX 4060" } };
            var host = new Demo { Settings = set, Last = snap, Gpus = gpus };
            for (int i = 0; i < Ui.SettingsWindow.Tabs.Length; i++)
            {
                var w = new Ui.SettingsWindow(host, i);
                var frame = w.Frame();
                w.Content = null;
                Save(frame, Path.Combine(folder, "settings-" + Ui.SettingsWindow.Tabs[i].Replace(' ', '-').ToLowerInvariant() + ".png"), 684, 604);
            }
        }

        private static Snapshot Sample()
        {
            var s = new Snapshot
            {
                Cpu = 26, Ram = 49, RamUsedGb = 15.6, RamTotalGb = 31.9, NetPct = 1, DownBps = 2.4 * 1048576, UpBps = 180 * 1024,
                Tokens = 12_400_000_000, TokensReady = true,
                Trades = new TradesInfo { GrandTotal = 1_906_000_000, Runs = 4_000_000, Screener = 1_895_000_000, Exam = 6_200_000, Dev = 3_100_000, Claims = 1_500_000, OldLab = 199_000, Paper = 940, Demo = 60, Updated = "2027-01-01T00:00:00Z" },
                Prayer = new PrayerInfo { Name = "Asr", NameAr = "\u0627\u0644\u0639\u0635\u0631", Local = new DateTime(2027, 1, 1, 14, 52, 0), Remaining = TimeSpan.FromMinutes(125), Kind = PrayerKind.Normal, Key = "demo" }
            };
            s.Gpus.Add(new GpuValue { Name = "RTX 5060 Ti", Pct = 14 });
            s.Gpus.Add(new GpuValue { Name = "RTX 4060", Pct = 3 });
            s.Disks.Add(new DiskValue { Letter = "C:", Pct = 4 });
            s.Disks.Add(new DiskValue { Letter = "D:", Pct = 0 });
            return s;
        }

        private static void Save(FrameworkElement e, string file, double w, double h)
        {
            e.Measure(new Size(w > 0 ? w : double.PositiveInfinity, h > 0 ? h : double.PositiveInfinity));
            var size = w > 0 ? new Size(w, h) : e.DesiredSize;
            e.Arrange(new Rect(size));
            e.UpdateLayout();
            var bmp = new RenderTargetBitmap((int)Math.Ceiling(size.Width * 2), (int)Math.Ceiling(size.Height * 2), 192, 192, PixelFormats.Pbgra32);
            bmp.Render(e);
            var png = new PngBitmapEncoder();
            png.Frames.Add(BitmapFrame.Create(bmp));
            using (var f = File.Create(file)) png.Save(f);
        }
    }
}
