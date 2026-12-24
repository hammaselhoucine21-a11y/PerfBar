using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using PerfBar.Metrics;

namespace PerfBar
{
    /// <summary>Checks for settings migration, item order and the optional items. Run with <c>PerfBar.exe --test</c>.</summary>
    internal static class SettingsTests
    {
        public static List<string> Run()
        {
            var fail = new List<string>();
            Action<bool, string> check = (ok, name) => { if (!ok) fail.Add(name); };

            var old = Settings.Parse("{\"Opacity\":\"Low\",\"PrayerBar\":false,\"HiddenScreens\":[\"DISPLAY2\"],\"Acrylic\":false}");
            check(old.OpacityPct == 20 && !old.Acrylic, "v1 opacity and blur are kept");
            check(old.ScreenMode("DISPLAY2", false) == "Off", "v1 hidden screen stays off");
            check(old.Items.Length == 9 && !old.Items.First(i => i.Type == "prayer").On, "v1 prayer-off is kept");
            check(old.ScreenMode("X", true) == "Small" && old.ScreenMode("X", false) == "Full", "default screen modes");

            var junk = Settings.Parse("{\"Items\":[{\"Type\":\"nope\"},{\"Type\":\"cpu\"}],\"Size\":999,\"City\":\"Atlantis\",\"Accent\":\"red\"}");
            check(junk.Items.Length == 1 && junk.Items[0].Id != null && junk.Size == 150 && junk.City == "Oujda" && junk.Accent == "#4f7dff", "bad values are repaired");

            var items = Settings.DefaultItems();
            var moved = Ui.SettingsWindow.Move(items, items[0], 3);
            check(moved[2] == items[0] && moved.Length == items.Length, "move down");
            moved = Ui.SettingsWindow.Move(items, items[4], 0);
            check(moved[0] == items[4] && moved[1] == items[0], "move up");

            check(ItemCatalog.All.Select(d => d.Type).Distinct().Count() == ItemCatalog.All.Length, "item types are unique");
            check(ExtraSource.IsLocal(new Uri("http://127.0.0.1:8000/x")) && ExtraSource.IsLocal(new Uri("http://192.168.1.4/x")), "local links allowed");
            check(!ExtraSource.IsLocal(new Uri("http://example.com/x")) && !ExtraSource.IsLocal(new Uri("http://172.32.0.1/")) && !ExtraSource.IsLocal(new Uri("file:///c:/x")), "other links refused");
            check(ExtraSource.Pick("{\"a\":{\"b\":42}}", "a.b") == "42" && ExtraSource.Pick(" 7 ", null) == "7" && ExtraSource.Pick("{}", "a") == "–", "custom number field");
            var now = new DateTime(2026, 12, 24, 12, 0, 0);
            check(ExtraSource.Countdown("2026-12-26", now) == "1d 12h" && ExtraSource.Countdown("x", now) == "set a date", "countdown");
            check(ExtraSource.Ramadan(now).StartsWith("in ") && ExtraSource.Hijri(now).EndsWith("1448"), "Hijri calendar");
            PrayerCalc.SetCity("Casablanca");
            var casa = PrayerCalc.Day(now.Date, null)[1];
            PrayerCalc.SetCity("Oujda");
            check((casa - PrayerCalc.Day(now.Date, null)[1]).TotalMinutes > 15, "city changes the times");
            Click(fail);
            return fail;
        }

        /// <summary>Presses every button, switch and tile of every settings tab on an unshown window: none may throw.</summary>
        private static void Click(List<string> fail)
        {
            Ui.Chime.Muted = true;
            var snap = new Snapshot();
            for (int tab = 0; tab < Ui.SettingsWindow.Tabs.Length; tab++)
            {
                for (int n = 0; ; n++)
                {
                    var host = new Host { Settings = Settings.Fresh(), Last = snap };
                    var w = new Ui.SettingsWindow(host, tab);
                    var found = new List<Border>();
                    Collect(w.Frame(), found);
                    if (n >= found.Count) { if (found.Count < 3) fail.Add("tab " + tab + ": no controls found"); break; }
                    try
                    {
                        found[n].RaiseEvent(new MouseButtonEventArgs(Mouse.PrimaryDevice, 0, MouseButton.Left) { RoutedEvent = UIElement.MouseLeftButtonUpEvent });
                        Settings.Parse(System.Text.Json.JsonSerializer.Serialize(host.Settings));
                    }
                    catch (Exception e) { fail.Add("tab " + tab + " control " + n + ": " + e.Message); }
                }
            }
        }

        private static void Collect(DependencyObject o, List<Border> into)
        {
            var b = o as Border;
            if (b != null && b.Cursor == Cursors.Hand) into.Add(b);
            foreach (var child in LogicalTreeHelper.GetChildren(o))
            {
                var d = child as DependencyObject;
                if (d != null) Collect(d, into);
            }
        }

        private sealed class Host : Ui.ISettingsHost
        {
            public Settings Settings { get; set; }
            public Snapshot Last { get; set; }
            public IReadOnlyList<Native.GpuAdapter> Gpus { get { return null; } }
            public void Apply() { }
            public void SetAutostart(bool on) { }
            public void PreviewGlow() { }
            public void Quit() { }
        }
    }
}
