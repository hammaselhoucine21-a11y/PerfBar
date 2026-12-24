using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Threading;
using PerfBar.Metrics;
using PerfBar.Native;

namespace PerfBar
{
    /// <summary>One glass pill pinned to an edge of one monitor. Which items it shows and how it looks come from Settings.</summary>
    internal partial class BarWindow : Window
    {
        public const double PillHeight = 30;     // DIPs at size 100 %
        public const double EdgeMargin = 8;      // DIPs from the screen edge

        private static readonly string[] DiskColors = { "#ff8787", "#ffa94d", "#f783ac", "#da77f2" };
        private static readonly string[] SmallTypes = { "cpu", "ram", "gpu1", "gpu2", "prayer" };

        private readonly MonitorInfo _mon;
        private readonly Settings _set;
        private readonly string _screenMode;
        private Snapshot _snap;
        private IntPtr _hwnd;
        private bool _ready;
        private string _sig = "";
        private readonly List<Action> _fill = new List<Action>();
        private Theme _theme;

        public event Action Clicked;             // only when click-through is off
        public bool Suppressed { get; private set; }

        public MonitorInfo Monitor { get { return _mon; } }

        internal BarWindow(MonitorInfo mon, Settings set, Snapshot snap)
        {
            InitializeComponent();
            _mon = mon; _set = set; _snap = snap;
            _screenMode = set.ScreenMode(mon.Device, mon.Portrait);
            _theme = Theme.Get(set.Theme);
            Left = mon.X; Top = mon.Y;
            Pill.LayoutTransform = new ScaleTransform(set.Size / 100.0, set.Size / 100.0);
            Pill.CornerRadius = new CornerRadius(PillHeight / 2 * set.Roundness / 100.0);
            Pill.BorderBrush = Theme.Brush(_theme.Border);
            SourceInitialized += OnInit;
        }

        private double Scale { get { return VisualTreeHelper.GetDpi(this).DpiScaleX; } }

        private void OnInit(object sender, EventArgs e)
        {
            _hwnd = new WindowInteropHelper(this).Handle;
            // no taskbar / Alt+Tab entry, never takes focus, always on top; click-through unless switched off
            long style = Win32.WS_EX_LAYERED | Win32.WS_EX_TOOLWINDOW | Win32.WS_EX_NOACTIVATE | Win32.WS_EX_TOPMOST;
            if (_set.ClickThrough) style |= Win32.WS_EX_TRANSPARENT;
            else
            {
                IsHitTestVisible = true;
                Cursor = System.Windows.Input.Cursors.Hand;
                MouseUp += delegate { var h = Clicked; if (h != null) h(); };
            }
            Win32.AddExStyle(_hwnd, style);
            _ready = true;
            Refresh(true);
            ApplyAppearance();
        }

        protected override void OnDpiChanged(DpiScale oldDpi, DpiScale newDpi)
        {
            base.OnDpiChanged(oldDpi, newDpi);
            Dispatcher.BeginInvoke(new Action(() => { if (_ready) { Refresh(true); ApplyAppearance(); } }), DispatcherPriority.Background);
        }

        // ---------------------------------------------------------------- appearance

        public void ApplyAppearance()
        {
            if (!_ready) return;
            double o = _set.OpacityPct / 100.0;
            var bg = _theme.Back;
            if (_set.Acrylic)
            {
                byte a = (byte)Math.Round((0.15 + 0.60 * o) * 255);
                // a click-catching bar needs a nearly invisible, not a fully transparent, surface
                Pill.Background = _set.ClickThrough ? Brushes.Transparent : Theme.Brush(Color.FromArgb(1, bg.R, bg.G, bg.B));
                Win32.SetAccent(_hwnd, Win32.ACCENT_ENABLE_ACRYLICBLURBEHIND, ((uint)a << 24) | ((uint)bg.B << 16) | ((uint)bg.G << 8) | bg.R);
            }
            else
            {
                Win32.SetAccent(_hwnd, Win32.ACCENT_DISABLED, 0);
                Pill.Background = Theme.Brush(Color.FromArgb((byte)Math.Round((0.30 + 0.70 * o) * 255), bg.R, bg.G, bg.B));
            }
            ApplyRegion();
        }

        /// <summary>Clip the blur to the pill shape.</summary>
        private void ApplyRegion()
        {
            if (!_ready) return;
            RECT r;
            if (!_set.Acrylic || !Win32.GetWindowRect(_hwnd, out r)) { Win32.SetWindowRgn(_hwnd, IntPtr.Zero, true); return; }
            int w = r.Right - r.Left, h = r.Bottom - r.Top;
            int d = (int)Math.Round(h * _set.Roundness / 100.0);
            IntPtr rgn = Win32.CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
            Win32.SetWindowRgn(_hwnd, rgn, true);     // the system owns rgn afterwards
        }

        // ---------------------------------------------------------------- content

        private static string Pct(double v) { return ((int)Math.Round(Math.Max(0, Math.Min(100, v)))).ToString(CultureInfo.InvariantCulture).PadLeft(2, ' ') + "%"; }

        /// <summary>"↓ 11.8 MB/s": KB/s under 1 MB/s, MB/s above. The width padding goes in front of the arrow.</summary>
        private static string Rate(string arrow, double bytesPerSec)
        {
            string num, unit;
            if (bytesPerSec < 1048576.0) { num = (bytesPerSec / 1024.0).ToString("F1", CultureInfo.InvariantCulture); unit = "KB/s"; }
            else { num = (bytesPerSec / 1048576.0).ToString("F1", CultureInfo.InvariantCulture); unit = "MB/s"; }
            return new string(' ', Math.Max(0, 5 - num.Length)) + arrow + " " + num + " " + unit;
        }

        private TextBlock Text(string s, Brush b, bool bold, Thickness m)
        {
            return new TextBlock
            {
                Text = s, Foreground = b, Margin = m, VerticalAlignment = VerticalAlignment.Center,
                FontWeight = bold ? FontWeights.SemiBold : FontWeights.Normal
            };
        }

        private Ellipse Dot(Brush fill)
        {
            return new Ellipse
            {
                Width = 6, Height = 6, Fill = fill, Margin = new Thickness(0, 1, 5, 0), VerticalAlignment = VerticalAlignment.Center,
                Visibility = _set.DotsLabels == "Labels" ? Visibility.Collapsed : Visibility.Visible
            };
        }

        private TextBlock LabelText(string s)
        {
            var t = Text(s, Theme.Brush(_theme.Label), false, new Thickness(0, 0, 4, 0));
            if (_set.DotsLabels == "Dots" || string.IsNullOrEmpty(s)) t.Visibility = Visibility.Collapsed;
            return t;
        }

        private StackPanel Row(Thickness outer)
        {
            return new StackPanel { Orientation = Orientation.Horizontal, Margin = outer, VerticalAlignment = VerticalAlignment.Center };
        }

        /// <summary>Dot, label, value; the value is refreshed by <paramref name="value"/>.</summary>
        private StackPanel Add(Panel into, string color, string label, Func<string> value, Thickness outer)
        {
            var sp = Row(outer);
            sp.Children.Add(Dot(Theme.Hex(color)));
            sp.Children.Add(LabelText(label));
            var v = Text("", Theme.Brush(_theme.Value), true, new Thickness(0));
            sp.Children.Add(v);
            into.Children.Add(sp);
            _fill.Add(() => v.Text = value());
            return sp;
        }

        private void AddSep()
        {
            Host.Children.Add(new Rectangle
            {
                Width = 1, Height = 12, Fill = Theme.Brush(_theme.Sep),
                Margin = new Thickness(_set.Spacing, 0, _set.Spacing, 0), VerticalAlignment = VerticalAlignment.Center
            });
        }

        private double TextWidth(string text, FontWeight weight)
        {
            var ft = new FormattedText(text, CultureInfo.InvariantCulture, FlowDirection.LeftToRight,
                new Typeface(FontFamily, FontStyles.Normal, weight, FontStretches.Normal), FontSize, Brushes.White, Scale);
            return ft.WidthIncludingTrailingWhitespace;
        }

        /// <summary>Next prayer in a capsule of fixed width, so the pill does not jump every minute. Amber when close, gold at the time.</summary>
        private void AddPrayer(ItemConfig it)
        {
            string name = _snap.Prayer.Name;
            double w = 6 + 5 + TextWidth(name, FontWeights.Normal) + 4 + TextWidth("00:00 · 0h 00m", FontWeights.SemiBold) + 20;
            var dot = Dot(Theme.Hex(it.Color ?? "#3ddc97"));
            var label = Text("", Theme.Brush(_theme.Label), false, new Thickness(0, 0, 4, 0));
            var val = Text("", Theme.Brush(_theme.Value), true, new Thickness(0));
            var inner = Row(new Thickness(0));
            inner.HorizontalAlignment = HorizontalAlignment.Center;
            inner.Children.Add(dot); inner.Children.Add(label); inner.Children.Add(val);
            var cap = new Border
            {
                Width = Math.Ceiling(w), Height = 22, CornerRadius = new CornerRadius(11 * _set.Roundness / 100.0), BorderThickness = new Thickness(1),
                BorderBrush = Brushes.Transparent, Background = Brushes.Transparent,
                VerticalAlignment = VerticalAlignment.Center, Child = inner
            };
            Host.Children.Add(cap);
            _fill.Add(() =>
            {
                var p = _snap.Prayer;
                if (p == null) return;
                label.Text = p.Name;
                string time = p.Local.ToString("HH:mm", CultureInfo.InvariantCulture);
                bool now = p.Kind == PrayerKind.Now, soon = p.Kind == PrayerKind.Soon;
                val.Text = now ? "NOW" : time + " · " + PrayerCalc.FormatRemaining(p.Remaining);
                var tint = now ? Color.FromRgb(0xff, 0xd1, 0x66) : Color.FromRgb(0xff, 0xb4, 0x54);
                if (now || soon)
                {
                    cap.Background = Theme.Brush(Color.FromArgb(0x46, tint.R, tint.G, tint.B));
                    cap.BorderBrush = Theme.Brush(Color.FromArgb(0xAA, tint.R, tint.G, tint.B));
                    dot.Fill = Theme.Brush(tint);
                    val.Foreground = _theme.IsLight ? Theme.Brush(Color.FromRgb(0x7a, 0x4b, 0x00)) : Theme.Brush(Color.FromRgb(0xff, 0xe2, 0x9a));
                }
                else
                {
                    cap.Background = Brushes.Transparent; cap.BorderBrush = Brushes.Transparent;
                    dot.Fill = Theme.Hex(it.Color ?? "#3ddc97"); val.Foreground = Theme.Brush(_theme.Value);
                }
            });
        }

        private List<ItemConfig> Wanted()
        {
            return _set.Items.Where(i =>
                i.On &&
                (_screenMode != "Small" || SmallTypes.Contains(i.Type)) &&
                (i.Type != "gpu1" || _snap.Gpus.Count >= 1) &&
                (i.Type != "gpu2" || _snap.Gpus.Count >= 2) &&
                (i.Type != "disks" || _snap.Disks.Count > 0) &&
                (i.Type != "prayer" || _snap.Prayer != null)).ToList();
        }

        /// <param name="compact">0 = full, 1 = short trades text, 2 = also no network speeds.</param>
        private void Build(List<ItemConfig> items, int compact)
        {
            Host.Children.Clear(); _fill.Clear();
            foreach (var item in items)
            {
                var it = item;
                var def = ItemCatalog.Find(it.Type);
                string color = it.Color ?? def.Color;
                string label = it.Label ?? def.Label;
                if (Host.Children.Count > 0) AddSep();
                switch (it.Type)
                {
                    case "cpu": Add(Host, color, label, () => Pct(_snap.Cpu), new Thickness(0)); break;
                    case "ram": Add(Host, color, label, () => Pct(_snap.Ram), new Thickness(0)); break;
                    case "gpu1":
                    case "gpu2":
                        int g = it.Type == "gpu1" ? 0 : 1;
                        Add(Host, color, label, () => g < _snap.Gpus.Count ? Pct(_snap.Gpus[g].Pct) : "–", new Thickness(0));
                        break;
                    case "net":
                        var row = Add(Host, color, label, () => Pct(_snap.NetPct), new Thickness(0));
                        if (compact < 2)
                        {
                            var down = Text("", Theme.Brush(_theme.Value), true, new Thickness(8, 0, 0, 0));
                            var up = Text("", Theme.Brush(_theme.Value), true, new Thickness(8, 0, 0, 0));
                            row.Children.Add(down); row.Children.Add(up);
                            _fill.Add(() => { down.Text = Rate("↓", _snap.DownBps); up.Text = Rate("↑", _snap.UpBps); });
                        }
                        break;
                    case "disks":
                        for (int d = 0; d < _snap.Disks.Count; d++)
                        {
                            int i = d;
                            Add(Host, DiskColors[i % DiskColors.Length], _snap.Disks[i].Letter,
                                () => i < _snap.Disks.Count ? Pct(_snap.Disks[i].Pct) : "–", new Thickness(i == 0 ? 0 : 9, 0, 0, 0));
                        }
                        break;
                    case "trades":
                        bool shortText = compact >= 1;
                        Add(Host, color, label, () => _snap.Trades == null ? "–" : shortText ? _snap.Trades.Compact() : _snap.Trades.Full(), new Thickness(0));
                        break;
                    case "tokens": Add(Host, color, label, () => _snap.TokensReady ? TokenSource.Format(_snap.Tokens) : "--", new Thickness(0)); break;
                    case "prayer": AddPrayer(it); break;
                    default: Add(Host, color, label, () => _snap.Extra.Get(it.Id), new Thickness(0)); break;
                }
            }
        }

        private double DesiredWidthDip
        {
            get { Pill.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity)); return Pill.DesiredSize.Width; }
        }

        private void FillTexts() { foreach (var f in _fill) f(); }

        /// <summary>Full layout first; on a narrow screen shorten texts, then leave items off the end until it fits.</summary>
        private void Rebuild()
        {
            double monDip = _mon.W / Scale;
            var items = Wanted();
            for (int compact = 0; ; compact++)
            {
                Build(items, Math.Min(compact, 2));
                FillTexts();                       // measure with real text
                if (DesiredWidthDip <= monDip * 0.94) break;
                if (compact >= 2)
                {
                    if (items.Count <= 1) break;
                    items.RemoveAt(items.Count - 1);
                }
            }
        }

        private string Signature()
        {
            var sb = new StringBuilder();
            sb.Append(_snap.Gpus.Count).Append('|');
            foreach (var d in _snap.Disks) sb.Append(d.Letter);
            sb.Append('|').Append(_snap.Prayer == null ? "-" : _snap.Prayer.Name);
            sb.Append('|').Append(_snap.Trades == null ? "-" : _snap.Trades.Full());
            foreach (var kv in _snap.Extra.Text) sb.Append('|').Append(kv.Value.Length / 4);     // text length decides what fits
            return sb.ToString();
        }

        // ---------------------------------------------------------------- update / placement

        public void Update(Snapshot s)
        {
            _snap = s;
            if (_ready && !Suppressed) Refresh(false);
        }

        private void Refresh(bool force)
        {
            string sig = Signature();
            if (force || sig != _sig) { _sig = sig; Rebuild(); } else FillTexts();
            Place(force);
        }

        private void Place(bool force)
        {
            double sc = Scale;
            int w = (int)Math.Ceiling(DesiredWidthDip * sc);
            int h = (int)Math.Round(PillHeight * _set.Size / 100.0 * sc);
            int m = (int)Math.Round(EdgeMargin * sc);
            int x = _set.Position == "TopLeft" ? _mon.X + m : _set.Position == "TopRight" ? _mon.X + _mon.W - w - m : _mon.X + (_mon.W - w) / 2;
            int y = _set.Position == "Bottom" ? _mon.WorkBottom - h - m : _mon.Y + m;

            RECT cur;
            bool same = Win32.GetWindowRect(_hwnd, out cur) &&
                        cur.Left == x && cur.Top == y && (cur.Right - cur.Left) == w && (cur.Bottom - cur.Top) == h;
            if (same && !force) return;

            Win32.SetWindowPos(_hwnd, Win32.HWND_TOPMOST, x, y, w, h, Win32.SWP_NOACTIVATE | Win32.SWP_SHOWWINDOW);
            if (!same) ApplyRegion();
        }

        /// <summary>Hidden while a full-screen program covers this monitor.</summary>
        public void Suppress(bool on)
        {
            if (on == Suppressed) return;
            Suppressed = on;
            if (on) Hide();
            else if (_set.Visible) { Show(); if (_ready) Refresh(true); }
        }

        /// <summary>Called every second so the pill stays above other topmost windows.</summary>
        public void KeepOnTop()
        {
            if (!_ready || !IsVisible) return;
            Win32.SetWindowPos(_hwnd, Win32.HWND_TOPMOST, 0, 0, 0, 0, Win32.SWP_NOMOVE | Win32.SWP_NOSIZE | Win32.SWP_NOACTIVATE);
        }

        /// <summary>The pill alone, laid out without a window (used for the pictures in the README).</summary>
        internal FrameworkElement Preview()
        {
            var bg = _theme.Back;
            Pill.Background = Theme.Brush(Color.FromArgb((byte)Math.Round((0.30 + 0.70 * _set.OpacityPct / 100.0) * 255), bg.R, bg.G, bg.B));
            Rebuild();
            var pill = Pill;
            Content = null;
            pill.Height = PillHeight;
            System.Windows.Documents.TextElement.SetFontFamily(pill, FontFamily);
            System.Windows.Documents.TextElement.SetFontSize(pill, FontSize);
            return pill;
        }
    }

    /// <summary>Colours of the bar.</summary>
    internal sealed class Theme
    {
        public string Name;
        public Color Back, Label, Value, Sep, Border;
        public bool IsLight;

        private static Theme T(string name, string back, bool light)
        {
            var ink = light ? Color.FromRgb(20, 24, 32) : Colors.White;
            return new Theme
            {
                Name = name, Back = (Color)ColorConverter.ConvertFromString(back), IsLight = light,
                Label = Color.FromArgb(0xA8, ink.R, ink.G, ink.B), Value = ink,
                Sep = Color.FromArgb(0x30, ink.R, ink.G, ink.B), Border = Color.FromArgb(0x29, ink.R, ink.G, ink.B)
            };
        }

        public static readonly Theme[] All =
        {
            T("Dark", "#1c1c20", false), T("Light", "#eceef3", true), T("Black", "#000000", false),
            T("Emerald", "#0f2b24", false), T("Midnight", "#101a3a", false), T("Rose", "#38161f", false),
        };

        public static Theme Get(string name) { return All.FirstOrDefault(t => t.Name == name) ?? All[0]; }

        private static readonly Dictionary<Color, Brush> _brushes = new Dictionary<Color, Brush>();
        public static Brush Brush(Color c)
        {
            Brush b;
            if (!_brushes.TryGetValue(c, out b)) { b = new SolidColorBrush(c); b.Freeze(); _brushes[c] = b; }
            return b;
        }

        public static Brush Hex(string hex)
        {
            try { return Brush((Color)ColorConverter.ConvertFromString(hex)); }
            catch { return Brushes.Gray; }
        }
    }
}
