using System;
using System.Text;
using PerfBar.Metrics;
using PerfBar.Native;
using SD = System.Drawing;
using WF = System.Windows.Forms;

namespace PerfBar
{
    /// <summary>System tray icon and its short right-click menu; everything else is in the settings window.</summary>
    internal sealed class TrayIcon : IDisposable
    {
        private readonly WF.NotifyIcon _ni;
        private readonly SD.Icon _icon;
        private readonly IntPtr _hIcon;
        private readonly Settings _set;
        private readonly WF.ToolStripMenuItem _show, _screens, _themes, _auto;
        private int _tipTicks;

        public event Action OpenSettings;
        public event Action ToggleVisible;
        public event Action<bool> AutostartChanged;
        public event Action Changed;                 // a screen or theme was picked in the menu
        public event Action PreviewGlow;
        public event Action ExitRequested;

        public TrayIcon(Settings s)
        {
            _set = s;

            var bmp = new SD.Bitmap(32, 32);
            using (var g = SD.Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SD.Drawing2D.SmoothingMode.AntiAlias;
                using (var bg = new SD.SolidBrush(SD.Color.FromArgb(255, 36, 38, 44))) g.FillEllipse(bg, 0, 0, 31, 31);
                var cols = new[] { SD.Color.FromArgb(77, 171, 247), SD.Color.FromArgb(105, 219, 124), SD.Color.FromArgb(255, 212, 59) };
                int[] hs = { 11, 17, 8 };
                for (int i = 0; i < 3; i++)
                    using (var b = new SD.SolidBrush(cols[i])) g.FillRectangle(b, 7 + i * 6, 23 - hs[i], 4, hs[i]);
            }
            _hIcon = bmp.GetHicon();
            _icon = SD.Icon.FromHandle(_hIcon);
            bmp.Dispose();

            var menu = new WF.ContextMenuStrip { Renderer = new WF.ToolStripProfessionalRenderer(new DarkColors()), ForeColor = SD.Color.FromArgb(238, 240, 245), ShowImageMargin = false, ShowCheckMargin = true };
            var settings = Item("Settings…", () => Raise(OpenSettings));
            settings.Font = new SD.Font(settings.Font, SD.FontStyle.Bold);
            _show = Item("Show the bar", () => Raise(ToggleVisible));
            _screens = new WF.ToolStripMenuItem("Screens");
            _themes = new WF.ToolStripMenuItem("Theme");
            _auto = Item("Start with Windows", () => { var h = AutostartChanged; if (h != null) h(!_auto.Checked); });
            menu.Items.Add(settings);
            menu.Items.Add(_show);
            menu.Items.Add(_screens);
            menu.Items.Add(_themes);
            menu.Items.Add(Item("Preview the prayer glow", () => Raise(PreviewGlow)));
            menu.Items.Add(new WF.ToolStripSeparator());
            menu.Items.Add(_auto);
            menu.Items.Add(Item("Quit PerfBar", () => Raise(ExitRequested)));
            // a placeholder so the sub-menus have their arrows before the first opening
            _screens.DropDownItems.Add("…");
            _themes.DropDownItems.Add("…");
            menu.Opening += delegate { Refresh(); };

            _ni = new WF.NotifyIcon { Icon = _icon, Text = "PerfBar", ContextMenuStrip = menu, Visible = true };
            _ni.MouseClick += delegate (object o, WF.MouseEventArgs e) { if (e.Button == WF.MouseButtons.Left) Raise(ToggleVisible); };
            _ni.DoubleClick += delegate { Raise(OpenSettings); };
        }

        private static WF.ToolStripMenuItem Item(string text, Action click)
        {
            return new WF.ToolStripMenuItem(text, null, delegate { click(); });
        }

        private static void Raise(Action a) { if (a != null) a(); }

        private static void Dark(WF.ToolStripMenuItem parent)
        {
            var d = (WF.ToolStripDropDownMenu)parent.DropDown;
            d.ShowImageMargin = false; d.ShowCheckMargin = true;
            foreach (WF.ToolStripItem i in parent.DropDownItems) i.ForeColor = SD.Color.FromArgb(238, 240, 245);
        }

        /// <summary>Built each time the menu opens, so plugged and unplugged screens show up.</summary>
        private void Refresh()
        {
            _show.Checked = _set.Visible;
            _auto.Checked = _set.StartWithWindows;
            _screens.DropDownItems.Clear();
            foreach (var mon in Win32.GetMonitors())
            {
                var m = mon;
                bool on = _set.ScreenMode(m.Device, m.Portrait) != "Off";
                var it = Item(m.Label, () => { _set.SetScreenMode(m.Device, on ? "Off" : m.Portrait ? "Small" : "Full"); Raise(Changed); });
                it.Checked = on;
                _screens.DropDownItems.Add(it);
            }
            Dark(_screens);
            _themes.DropDownItems.Clear();
            foreach (var th in Theme.All)
            {
                string name = th.Name;
                var it = Item(name, () => { _set.Theme = name; Raise(Changed); });
                it.Checked = _set.Theme == name;
                _themes.DropDownItems.Add(it);
            }
            Dark(_themes);
        }

        /// <summary>Tooltip of the tray icon; refreshed about every 10 seconds.</summary>
        public void Update(Snapshot s)
        {
            if (_tipTicks++ % 10 != 0) return;
            var sb = new StringBuilder("PerfBar · double-click for settings");
            sb.Append('\n').Append("CPU ").Append((int)s.Cpu).Append("% · RAM ").Append((int)s.Ram).Append('%');
            sb.Append('\n').Append(s.Trades == null ? "Trades –" : "Trades " + s.Trades.Full());
            string t = sb.ToString();
            if (t.Length > 127) t = t.Substring(0, 127);
            try { _ni.Text = t; } catch { }
        }

        public void Dispose()
        {
            _ni.Visible = false;
            _ni.Dispose();
            _icon.Dispose();
            Win32.DestroyIcon(_hIcon);
        }

        private sealed class DarkColors : WF.ProfessionalColorTable
        {
            private static readonly SD.Color Back = SD.Color.FromArgb(32, 34, 42), Hover = SD.Color.FromArgb(62, 96, 196), Edge = SD.Color.FromArgb(62, 66, 78);
            public override SD.Color ToolStripDropDownBackground { get { return Back; } }
            public override SD.Color ImageMarginGradientBegin { get { return Back; } }
            public override SD.Color ImageMarginGradientMiddle { get { return Back; } }
            public override SD.Color ImageMarginGradientEnd { get { return Back; } }
            public override SD.Color MenuBorder { get { return Edge; } }
            public override SD.Color MenuItemBorder { get { return Hover; } }
            public override SD.Color MenuItemSelected { get { return Hover; } }
            public override SD.Color MenuItemSelectedGradientBegin { get { return Hover; } }
            public override SD.Color MenuItemSelectedGradientEnd { get { return Hover; } }
            public override SD.Color MenuItemPressedGradientBegin { get { return Back; } }
            public override SD.Color MenuItemPressedGradientEnd { get { return Back; } }
            public override SD.Color CheckBackground { get { return Back; } }
            public override SD.Color CheckSelectedBackground { get { return Hover; } }
            public override SD.Color CheckPressedBackground { get { return Hover; } }
            public override SD.Color SeparatorDark { get { return Edge; } }
            public override SD.Color SeparatorLight { get { return Edge; } }
        }
    }
}
