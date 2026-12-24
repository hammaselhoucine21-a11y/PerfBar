using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Microsoft.Win32;

namespace PerfBar
{
    /// <summary>One item on the bar: what it is, whether it shows, and its own options.</summary>
    internal sealed class ItemConfig
    {
        public string Id { get; set; }          // unique, e.g. "cpu", "text-2"
        public string Type { get; set; }        // key into ItemCatalog
        public bool On { get; set; } = true;
        public string Label { get; set; }       // null = the default label
        public string Color { get; set; }       // null = the default dot colour
        public string Value { get; set; }       // option: seconds, countdown date, text, URL ...
        public string Extra { get; set; }       // second option: JSON field, countdown name
    }

    internal sealed class Settings
    {
        public bool Visible { get; set; } = true;
        public int RefreshMs { get; set; } = 1000;          // 500 / 1000 / 2000
        public bool Acrylic { get; set; } = true;           // false = plain tint, no blur
        public bool StartWithWindows { get; set; } = false;

        // items, in bar order (the array is replaced as a whole on every change: the sampler thread reads it)
        public ItemConfig[] Items { get; set; }

        // look
        public string Theme { get; set; } = "Dark";         // Dark / Light / Black / Emerald / Midnight / Rose
        public string Accent { get; set; } = "#4f7dff";
        public int Size { get; set; } = 100;                // percent, 80..150
        public int OpacityPct { get; set; } = -1;           // 0..100 (-1 = take it from the old Opacity value)
        public string Opacity { get; set; }                 // old setting (Low / Med / High), only read for migration
        public int Roundness { get; set; } = 100;           // percent of a full pill
        public int Spacing { get; set; } = 11;              // DIPs each side of a separator
        public string Position { get; set; } = "TopCentre"; // TopLeft / TopCentre / TopRight / Bottom
        public string DotsLabels { get; set; } = "Both";    // Both / Dots / Labels

        // screens
        public Dictionary<string, string> ScreenModes { get; set; } = new Dictionary<string, string>();   // monitor -> Full / Small / Off
        public string[] HiddenScreens { get; set; }         // old setting, only read for migration
        public bool HideOnFullscreen { get; set; } = true;
        public bool ClickThrough { get; set; } = true;      // false = a click on the bar opens Settings

        // prayer
        public bool PrayerBar { get; set; } = true;         // old setting, only read for migration
        public bool PrayerGlow { get; set; } = true;        // glowing screen frame at prayer time
        public bool PrayerSound { get; set; } = false;
        public int GlowSeconds { get; set; } = 60;
        public string GlowColor { get; set; } = "GreenGold";   // GreenGold / Blue / White
        public int[] PrayerAdjustMinutes { get; set; } = new int[5];   // Fajr, Dhuhr, Asr, Maghrib, Isha
        public string City { get; set; } = "Oujda";         // prayer times and weather

        public string ScreenMode(string device, bool portrait)
        {
            string m;
            if (device != null && ScreenModes.TryGetValue(device, out m)) return m;
            return portrait ? "Small" : "Full";
        }

        public void SetScreenMode(string device, string mode)
        {
            var d = new Dictionary<string, string>(ScreenModes);
            d[device] = mode;
            ScreenModes = d;
        }

        public bool Has(string type) { return Items.Any(i => i.On && i.Type == type); }

        private static string Dir { get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "PerfBar"); } }
        private static string FilePath { get { return Path.Combine(Dir, "settings.json"); } }

        public static Settings Load()
        {
            try
            {
                if (File.Exists(FilePath)) return Parse(File.ReadAllText(FilePath));
            }
            catch { }
            return Fresh();
        }

        internal static Settings Fresh() { var s = new Settings(); s.Normalize(); return s; }

        internal static Settings Parse(string json)
        {
            var s = JsonSerializer.Deserialize<Settings>(json) ?? new Settings();
            s.Normalize();
            return s;
        }

        public static ItemConfig[] DefaultItems()
        {
            var l = new List<ItemConfig>();
            foreach (var t in new[] { "cpu", "ram", "gpu1", "gpu2", "net", "trades", "prayer", "tokens", "disks" })
                l.Add(new ItemConfig { Id = t, Type = t, On = t != "disks" });
            return l.ToArray();
        }

        private void Normalize()
        {
            if (RefreshMs != 500 && RefreshMs != 1000 && RefreshMs != 2000) RefreshMs = 1000;
            if (PrayerAdjustMinutes == null || PrayerAdjustMinutes.Length != 5) PrayerAdjustMinutes = new int[5];
            if (ScreenModes == null) ScreenModes = new Dictionary<string, string>();
            if (HiddenScreens != null)
            {
                foreach (var d in HiddenScreens) ScreenModes[d] = "Off";
                HiddenScreens = null;
            }
            if (OpacityPct < 0) OpacityPct = Opacity == "Low" ? 20 : Opacity == "High" ? 85 : 50;
            Opacity = null;
            if (Items == null || Items.Length == 0)
            {
                Items = DefaultItems();
                if (!PrayerBar) foreach (var i in Items) if (i.Type == "prayer") i.On = false;
            }
            PrayerBar = true;
            Items = Items.Where(i => i != null && ItemCatalog.Find(i.Type) != null).ToArray();
            for (int i = 0; i < Items.Length; i++) if (string.IsNullOrEmpty(Items[i].Id)) Items[i].Id = Items[i].Type + "-" + i;
            Size = Math.Max(80, Math.Min(150, Size));
            OpacityPct = Math.Max(0, Math.Min(100, OpacityPct));
            Roundness = Math.Max(0, Math.Min(100, Roundness));
            Spacing = Math.Max(4, Math.Min(20, Spacing));
            GlowSeconds = Math.Max(15, Math.Min(180, GlowSeconds));
            if (string.IsNullOrEmpty(Accent) || Accent[0] != '#') Accent = "#4f7dff";
            if (Metrics.Cities.Find(City) == null) City = "Oujda";
        }

        public void Save()
        {
            try
            {
                Directory.CreateDirectory(Dir);
                File.WriteAllText(FilePath, JsonSerializer.Serialize(this, new JsonSerializerOptions { WriteIndented = true }));
            }
            catch { }
        }
    }

    /// <summary>Start with Windows = a value under HKCU\...\Run (current user, no admin needed).</summary>
    internal static class Autostart
    {
        private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
        private const string ValueName = "PerfBar";

        public static bool IsEnabled()
        {
            try
            {
                using (var k = Registry.CurrentUser.OpenSubKey(RunKey, false))
                    return k != null && k.GetValue(ValueName) != null;
            }
            catch { return false; }
        }

        public static void Set(bool enable)
        {
            try
            {
                using (var k = Registry.CurrentUser.OpenSubKey(RunKey, true) ?? Registry.CurrentUser.CreateSubKey(RunKey))
                {
                    if (enable) k.SetValue(ValueName, "\"" + Environment.ProcessPath + "\" --autostart");
                    else k.DeleteValue(ValueName, false);
                }
            }
            catch { }
        }
    }
}
