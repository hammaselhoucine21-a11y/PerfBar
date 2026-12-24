using System;
using System.Collections.Generic;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using PerfBar.Metrics;
using PerfBar.Native;

namespace PerfBar
{
    /// <summary>
    /// Prayer-time reminder for one monitor: a soft green glow along all four edges and corners with a golden light running
    /// around the border, plus a small banner under the pill. Click-through, never takes focus. It is drawn into a small
    /// bitmap (a quarter of the screen size) that WPF scales up, so it costs almost nothing.
    /// </summary>
    internal sealed class GlowWindow : Window
    {
        public static string Scheme = "GreenGold";   // GreenGold / Blue / White
        private const int Down = 4;                 // bitmap is 1/4 of the monitor size
        private const double CometLen = 0.16;       // light length as a share of the border
        private const double CometPeriod = 4.5;     // seconds for one lap

        private readonly MonitorInfo _mon;
        private readonly double _duration;
        private readonly WriteableBitmap _bmp;
        private readonly int _w, _h;
        private readonly int[] _buf;
        private readonly int[] _idx;                // pixels inside the glow band
        private readonly float[] _k;                // 0..1 falloff from the edge
        private readonly float[] _s;                // 0..1 position along the border
        private readonly DateTime _t0 = DateTime.UtcNow;
        private DispatcherTimer _timer;
        private IntPtr _hwnd;

        public GlowWindow(MonitorInfo mon, PrayerInfo p, double durationSeconds)
        {
            _mon = mon; _duration = durationSeconds;
            WindowStyle = WindowStyle.None; AllowsTransparency = true; Background = Brushes.Transparent;
            ResizeMode = ResizeMode.NoResize; ShowInTaskbar = false; ShowActivated = false; Topmost = true;
            Focusable = false; IsHitTestVisible = false; WindowStartupLocation = WindowStartupLocation.Manual;
            Left = mon.X; Top = mon.Y; Width = 200; Height = 200; Opacity = 0;
            FontFamily = new FontFamily("Segoe UI Variable Text, Segoe UI");

            _w = Math.Max(64, mon.W / Down); _h = Math.Max(64, mon.H / Down);
            _bmp = new WriteableBitmap(_w, _h, 96, 96, PixelFormats.Pbgra32, null);
            _buf = new int[_w * _h];
            double thick = Math.Max(14, 150.0 * (mon.Dpi / 96.0) / Down);
            double per = 2.0 * (_w + _h);
            var idx = new List<int>(); var kk = new List<float>(); var ss = new List<float>();
            for (int y = 0; y < _h; y++)
                for (int x = 0; x < _w; x++)
                {
                    double dl = x, dr = _w - 1 - x, dt = y, db = _h - 1 - y;
                    double d = Math.Min(Math.Min(dl, dr), Math.Min(dt, db));
                    if (d >= thick) continue;
                    double s;
                    if (d == dt) s = x;
                    else if (d == dr) s = _w + y;
                    else if (d == db) s = _w + _h + (_w - 1 - x);
                    else s = 2 * _w + _h + (_h - 1 - y);
                    idx.Add(y * _w + x); kk.Add((float)(1.0 - d / thick)); ss.Add((float)(s / per));
                }
            _idx = idx.ToArray(); _k = kk.ToArray(); _s = ss.ToArray();

            var grid = new Grid();
            grid.Children.Add(new Image { Source = _bmp, Stretch = Stretch.Fill });
            grid.Children.Add(Banner(p));
            Content = grid;

            SourceInitialized += OnInit;
            Closed += delegate { if (_timer != null) _timer.Stop(); };
        }

        private static UIElement Banner(PrayerInfo p)
        {
            var title = new TextBlock
            {
                Text = "حان وقت صلاة " + p.NameAr,        // حان وقت صلاة ...
                FontSize = 30, FontWeight = FontWeights.SemiBold, Foreground = new SolidColorBrush(Color.FromRgb(0xff, 0xe2, 0x9a)),
                FlowDirection = FlowDirection.RightToLeft, TextAlignment = TextAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center
            };
            var sub = new TextBlock
            {
                Text = "It's time for " + p.Name + "  ·  " + p.Local.ToString("HH:mm", CultureInfo.InvariantCulture) + "  ·  " + PrayerCalc.City,
                FontSize = 16, Foreground = new SolidColorBrush(Color.FromArgb(0xD7, 255, 255, 255)),
                TextAlignment = TextAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 4, 0, 0)
            };
            var sp = new StackPanel();
            sp.Children.Add(title); sp.Children.Add(sub);
            return new Border
            {
                Width = 560, CornerRadius = new CornerRadius(28), Padding = new Thickness(0, 12, 0, 14),
                Background = new SolidColorBrush(Color.FromArgb(0xAA, 20, 22, 28)),
                BorderBrush = new SolidColorBrush(Color.FromArgb(0x96, 0xff, 0xd1, 0x66)), BorderThickness = new Thickness(1.5),
                HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(0, 62, 0, 0), Child = sp
            };
        }

        private void OnInit(object sender, EventArgs e)
        {
            _hwnd = new WindowInteropHelper(this).Handle;
            Win32.AddExStyle(_hwnd, Win32.WS_EX_LAYERED | Win32.WS_EX_TRANSPARENT | Win32.WS_EX_TOOLWINDOW |
                                    Win32.WS_EX_NOACTIVATE | Win32.WS_EX_TOPMOST);
            Win32.SetWindowPos(_hwnd, Win32.HWND_TOPMOST, _mon.X, _mon.Y, _mon.W, _mon.H, Win32.SWP_NOACTIVATE | Win32.SWP_SHOWWINDOW);
            _timer = new DispatcherTimer(DispatcherPriority.Render) { Interval = TimeSpan.FromMilliseconds(40) };
            _timer.Tick += delegate { Frame(); };
            _timer.Start();
            Frame();
        }

        /// <summary>One still frame without a window (the README picture).</summary>
        internal FrameworkElement Preview()
        {
            Draw(1.2);
            var content = (FrameworkElement)Content;
            Content = null;
            System.Windows.Documents.TextElement.SetFontFamily(content, FontFamily);
            return content;
        }

        private void Frame()
        {
            double el = (DateTime.UtcNow - _t0).TotalSeconds;
            if (el >= _duration) { Close(); return; }
            Opacity = Math.Min(1.0, el / 1.0) * Math.Min(1.0, (_duration - el) / 2.5);     // fade in 1 s, fade out 2.5 s
            Draw(el);
        }

        private void Draw(double el)
        {
            double breath = 0.5 + 0.5 * Math.Sin(2 * Math.PI * el / 1.6);
            double cs = (el / CometPeriod) % 1.0;
            double baseMul = 0.55 + 0.45 * breath;

            double bR = 61, bG = 220, bB = 151;             // emerald and gold
            double cR = 255, cG = 220, cB = 120;
            if (Scheme == "Blue") { bR = 79; bG = 125; bB = 255; cR = 150; cG = 220; cB = 255; }
            else if (Scheme == "White") { bR = 200; bG = 210; bB = 225; cR = 255; cG = 255; cB = 255; }
            for (int i = 0; i < _idx.Length; i++)
            {
                double k = _k[i];
                double diff = Math.Abs(_s[i] - cs); if (diff > 0.5) diff = 1.0 - diff;
                double c = diff < CometLen ? Math.Pow(1.0 - diff / CometLen, 2.0) : 0.0;
                double a = k * k * k * baseMul * 0.85 + k * k * c * 0.9;
                if (a > 1) a = 1;
                double r = bR + (cR - bR) * c, g = bG + (cG - bG) * c, b = bB + (cB - bB) * c;
                int A = (int)(a * 255);
                _buf[_idx[i]] = (A << 24) | ((int)(r * a) << 16) | ((int)(g * a) << 8) | (int)(b * a);
            }
            _bmp.WritePixels(new Int32Rect(0, 0, _w, _h), _buf, _w * 4, 0);
        }
    }

    /// <summary>Starts / stops the prayer glow on every monitor.</summary>
    internal sealed class GlowController
    {
        private readonly List<GlowWindow> _wins = new List<GlowWindow>();
        public bool Active { get { return _wins.Count > 0; } }
        public event Action Started;

        public void Start(PrayerInfo p, double seconds)
        {
            Stop();
            foreach (var m in Win32.GetMonitors())
            {
                var w = new GlowWindow(m, p, seconds);
                GlowWindow cur = w;
                w.Closed += delegate { _wins.Remove(cur); };
                _wins.Add(w);
                w.Show();
            }
            var h = Started; if (h != null) h();
        }

        public void Stop()
        {
            foreach (var w in new List<GlowWindow>(_wins)) { try { w.Close(); } catch { } }
            _wins.Clear();
        }
    }
}
