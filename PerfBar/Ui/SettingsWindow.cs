using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shapes;
using PerfBar.Metrics;
using PerfBar.Native;

namespace PerfBar.Ui
{
    /// <summary>What the settings window can ask the app to do.</summary>
    internal interface ISettingsHost
    {
        Settings Settings { get; }
        Snapshot Last { get; }
        IReadOnlyList<GpuAdapter> Gpus { get; }
        void Apply();                        // save and redraw the bars
        void SetAutostart(bool on);
        void PreviewGlow();
        void Quit();
    }

    /// <summary>The small settings window: drag it by its title, every change shows on the bar at once.</summary>
    internal sealed class SettingsWindow : Window
    {
        public const string Version = "2.0";
        public static readonly string[] Tabs = { "My bar", "Add items", "Look", "Screens", "Prayer", "General" };

        private static readonly string[] Icons =
        {
            "M4,6 H20 M4,12 H20 M4,18 H16",
            "M12,5 V19 M5,12 H19",
            "M12,4 A8,8 0 1 1 11.9,4 M12,4 V20",
            "M3,5 H21 V17 H3 Z M9,21 H15",
            "M18,15 A8,8 0 0 1 9,6 A8,8 0 1 0 18,15 Z",
            "M4,7 H20 M4,17 H20 M9,4.5 V9.5 M15,14.5 V19.5",
        };

        private static readonly string[] Accents = { "#4f7dff", "#3ddc97", "#ffd166", "#ff922b", "#ff6b81", "#b197fc", "#66d9e8" };
        private static readonly string[] DotPalette = { "#4dabf7", "#b197fc", "#69db7c", "#38d9a9", "#ffd43b", "#ff922b", "#ff8787", "#f783ac", "#66d9e8", "#f1f3f5", "#868e96" };

        private readonly ISettingsHost _host;
        private Settings Set { get { return _host.Settings; } }
        private int _tab;
        private string _open;                    // item whose options are expanded
        private StackPanel _side;
        private ScrollViewer _scroll;
        private readonly Grid _root = new Grid();

        public SettingsWindow(ISettingsHost host, int tab = 0)
        {
            _host = host; _tab = tab;
            Title = "PerfBar Settings";
            WindowStyle = WindowStyle.None; AllowsTransparency = true; Background = Brushes.Transparent; ResizeMode = ResizeMode.NoResize;
            Width = 684; Height = 604; WindowStartupLocation = WindowStartupLocation.CenterScreen;
            FontFamily = new FontFamily("Segoe UI Variable Text, Segoe UI"); FontSize = 13;
            UseLayoutRounding = true;
            KeyDown += (o, e) => { if (e.Key == Key.Escape) Close(); };
            Content = Frame();
            Render();
        }

        /// <summary>The window's whole picture (also rendered off screen for the README).</summary>
        internal FrameworkElement Frame()
        {
            if (_root.Children.Count > 0) return _root;
            Ui.Accent = (Color)ColorConverter.ConvertFromString(Set.Accent);

            _root.Resources.Add(typeof(System.Windows.Controls.Primitives.ScrollBar), Ui.ThinScrollBar());
            var outer = new Border
            {
                Margin = new Thickness(12), CornerRadius = new CornerRadius(18), Background = Theme.Hex("#f8191b22"),
                BorderBrush = Theme.Brush(Color.FromArgb(0x24, 255, 255, 255)), BorderThickness = new Thickness(1),
                Effect = new System.Windows.Media.Effects.DropShadowEffect { BlurRadius = 24, ShadowDepth = 6, Opacity = 0.55, Color = Colors.Black }
            };
            var dock = new DockPanel();

            var title = new DockPanel { Height = 44, Background = Brushes.Transparent, LastChildFill = true };
            var close = Ui.Clickable(new Border { Width = 40, Background = Brushes.Transparent, Child = Centered(Ui.Text("✕", Ui.Soft, 14)) }, Close);
            var mini = Ui.Clickable(new Border { Width = 36, Background = Brushes.Transparent, Child = Centered(Ui.Text("–", Ui.Soft, 16)) }, () => WindowState = WindowState.Minimized);
            DockPanel.SetDock(close, Dock.Right); DockPanel.SetDock(mini, Dock.Right);
            title.Children.Add(close); title.Children.Add(mini);
            var head = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(14, 0, 0, 0) };
            head.Children.Add(Logo(22));
            head.Children.Add(Ui.Text("PerfBar Settings", Ui.Ink, 13.5, true, new Thickness(9, 0, 8, 0)));
            head.Children.Add(Ui.Text("v" + Version, Ui.Dim, 12));
            title.Children.Add(head);
            title.MouseLeftButtonDown += (o, e) => { try { DragMove(); } catch { } };
            var titleLine = new Border { BorderBrush = Ui.Line, BorderThickness = new Thickness(0, 0, 0, 1), Child = title };
            DockPanel.SetDock(titleLine, Dock.Top);
            dock.Children.Add(titleLine);

            var sideDock = new DockPanel { Width = 150, Margin = new Thickness(8, 10, 8, 10) };
            var quit = Ui.Clickable(new Border { Background = Brushes.Transparent, Padding = new Thickness(10, 6, 10, 6), Child = Ui.Text("Quit PerfBar", Ui.Dim) }, _host.Quit);
            DockPanel.SetDock(quit, Dock.Bottom);
            sideDock.Children.Add(quit);
            _side = new StackPanel();
            sideDock.Children.Add(_side);
            var sideLine = new Border { BorderBrush = Ui.Line, BorderThickness = new Thickness(0, 0, 1, 0), Child = sideDock };
            DockPanel.SetDock(sideLine, Dock.Left);
            dock.Children.Add(sideLine);

            var main = new DockPanel { Margin = new Thickness(16, 12, 8, 12) };
            var foot = new DockPanel { Margin = new Thickness(0, 10, 8, 0) };
            var done = Ui.Button("Done", Close, true);
            var reset = Ui.Button("Reset this tab", Reset);
            reset.Margin = new Thickness(0, 0, 8, 0);
            DockPanel.SetDock(done, Dock.Right); DockPanel.SetDock(reset, Dock.Right);
            foot.Children.Add(done); foot.Children.Add(reset);
            foot.Children.Add(Ui.Text("● Changes show on the bar right away", Theme.Hex("#6fd99a"), 12));
            DockPanel.SetDock(foot, Dock.Bottom);
            main.Children.Add(foot);
            _scroll = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Focusable = false };
            main.Children.Add(_scroll);
            dock.Children.Add(main);

            outer.Child = dock;
            _root.Children.Add(outer);
            System.Windows.Documents.TextElement.SetFontFamily(_root, new FontFamily("Segoe UI Variable Text, Segoe UI"));
            return _root;
        }

        private static FrameworkElement Centered(FrameworkElement e)
        {
            e.HorizontalAlignment = HorizontalAlignment.Center; e.VerticalAlignment = VerticalAlignment.Center;
            return e;
        }

        private static FrameworkElement Logo(double size)
        {
            var c = new Canvas { Width = 32, Height = 32 };
            var disc = new Ellipse { Width = 32, Height = 32, Fill = Theme.Hex("#2f323b") };
            c.Children.Add(disc);
            string[] cols = { "#4dabf7", "#69db7c", "#ffd43b" };
            double[] hs = { 11, 17, 8 };
            for (int i = 0; i < 3; i++)
            {
                var r = new Rectangle { Width = 4, Height = hs[i], Fill = Theme.Hex(cols[i]), RadiusX = 1, RadiusY = 1 };
                Canvas.SetLeft(r, 7.5 + i * 6.5); Canvas.SetTop(r, 24 - hs[i]);
                c.Children.Add(r);
            }
            return new Viewbox { Width = size, Height = size, Child = c };
        }

        private void Changed() { _host.Apply(); }

        public void Render()
        {
            Ui.Accent = (Color)ColorConverter.ConvertFromString(Set.Accent);
            _side.Children.Clear();
            for (int i = 0; i < Tabs.Length; i++)
            {
                int k = i;
                var sp = new StackPanel { Orientation = Orientation.Horizontal };
                sp.Children.Add(new Path
                {
                    Data = Geometry.Parse(Icons[i]), Stroke = k == _tab ? Ui.Ink : Ui.Soft, StrokeThickness = 1.8, Width = 24, Height = 24,
                    StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, RenderTransform = new ScaleTransform(0.65, 0.65),
                    RenderTransformOrigin = new Point(0.5, 0.5), Margin = new Thickness(-4, -4, 2, -4)
                });
                sp.Children.Add(Ui.Text(Tabs[i], k == _tab ? Ui.Ink : Ui.Soft, 13, k == _tab));
                var cell = new Border { Background = k == _tab ? Ui.AccentSoft : Brushes.Transparent, CornerRadius = new CornerRadius(9), Padding = new Thickness(10, 8, 10, 8), Margin = new Thickness(0, 0, 0, 2), Child = sp };
                Ui.Clickable(cell, () => { _tab = k; _open = null; _scroll.ScrollToTop(); Render(); });
                _side.Children.Add(cell);
            }

            var page = new StackPanel { Margin = new Thickness(0, 0, 8, 0) };
            switch (_tab)
            {
                case 0: MyBar(page); break;
                case 1: AddItems(page); break;
                case 2: Look(page); break;
                case 3: Screens(page); break;
                case 4: Prayer(page); break;
                default: General(page); break;
            }
            _scroll.Content = page;
        }

        private static void Header(Panel p, string title, string sub)
        {
            p.Children.Add(Ui.Text(title, Ui.Ink, 16, true));
            var s = Ui.Text(sub, Ui.Dim, 12, false, new Thickness(0, 1, 0, 10));
            s.TextWrapping = TextWrapping.Wrap;
            p.Children.Add(s);
        }

        private void Reset()
        {
            var f = Settings.Fresh();
            switch (_tab)
            {
                case 0:
                case 1: Set.Items = Settings.DefaultItems(); break;
                case 2:
                    Set.Theme = f.Theme; Set.Accent = f.Accent; Set.Size = f.Size; Set.OpacityPct = f.OpacityPct; Set.Roundness = f.Roundness;
                    Set.Spacing = f.Spacing; Set.Position = f.Position; Set.DotsLabels = f.DotsLabels; Set.Acrylic = f.Acrylic;
                    break;
                case 3: Set.ScreenModes = f.ScreenModes; Set.HideOnFullscreen = f.HideOnFullscreen; Set.ClickThrough = f.ClickThrough; break;
                case 4: Set.PrayerGlow = f.PrayerGlow; Set.PrayerSound = f.PrayerSound; Set.GlowSeconds = f.GlowSeconds; Set.GlowColor = f.GlowColor; Set.PrayerAdjustMinutes = new int[5]; Set.City = f.City; break;
                default: Set.RefreshMs = f.RefreshMs; Set.Visible = true; break;
            }
            Changed(); Render();
        }

        // ---------------------------------------------------------------- My bar

        private string Describe(ItemConfig it, ItemDef def)
        {
            var last = _host.Last;
            if ((it.Type == "gpu1" || it.Type == "gpu2") && _host.Gpus != null)
            {
                int i = it.Type == "gpu1" ? 0 : 1;
                return i < _host.Gpus.Count ? _host.Gpus[i].Name.Replace("NVIDIA GeForce ", "") : "not in this PC";
            }
            if (it.Type == "disks" && last != null && last.Disks.Count > 0) return string.Join(" ", last.Disks.Select(d => d.Letter));
            if (it.Type == "text" && !string.IsNullOrEmpty(it.Value)) return it.Value;
            if (it.Type == "countdown" && !string.IsNullOrEmpty(it.Value)) return it.Value;
            return def.Desc;
        }

        private void MyBar(Panel page)
        {
            Header(page, "My bar", "Turn items on or off. Drag ⋮⋮ to change the order, ⚙ for each item's options.");
            var list = new StackPanel();
            var rows = new List<Border>();
            foreach (var item in Set.Items)
            {
                var it = item;
                var def = ItemCatalog.Find(it.Type);
                var row = new DockPanel { Margin = new Thickness(6, 0, 12, 0), Height = 34 };

                var grip = new Border { Background = Brushes.Transparent, Width = 22, Cursor = Cursors.SizeNS, Child = Centered(Ui.Text("⋮⋮", Ui.Dim, 12)) };
                DockPanel.SetDock(grip, Dock.Left);
                row.Children.Add(grip);

                var tog = Ui.Toggle(it.On, v => { it.On = v; Changed(); });
                DockPanel.SetDock(tog, Dock.Right);
                row.Children.Add(tog);
                var gear = Ui.Clickable(new Border { Background = Brushes.Transparent, Width = 30, Child = Centered(Ui.Text("⚙", _open == it.Id ? Ui.AccentBrush : Ui.Dim, 14)) },
                    () => { _open = _open == it.Id ? null : it.Id; Render(); });
                DockPanel.SetDock(gear, Dock.Right);
                row.Children.Add(gear);

                var dot = new Ellipse { Width = 7, Height = 7, Fill = Theme.Hex(it.Color ?? def.Color), Margin = new Thickness(2, 0, 9, 0) };
                DockPanel.SetDock(dot, Dock.Left);
                row.Children.Add(dot);
                var name = Ui.Text(string.IsNullOrEmpty(it.Label) || it.Type == "gpu1" || it.Type == "gpu2" ? def.Name : def.Name + " · " + it.Label, Ui.Ink, 13, true);
                name.Width = 148;
                DockPanel.SetDock(name, Dock.Left);
                row.Children.Add(name);
                row.Children.Add(Ui.Text(Describe(it, def), Ui.Dim, 12));

                var box = new StackPanel();
                box.Children.Add(row);
                if (_open == it.Id) box.Children.Add(Options(it, def));
                var holder = new Border { BorderBrush = Ui.Line, BorderThickness = new Thickness(0, 0, 0, 1), Child = box, Background = Brushes.Transparent };
                rows.Add(holder);
                list.Children.Add(holder);
                Drag(grip, holder, list, rows, it);
            }
            page.Children.Add(new Border { Background = Ui.CardBack, BorderBrush = Ui.Line, BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(12), Child = list });
        }

        private void Drag(Border grip, Border holder, Panel list, List<Border> rows, ItemConfig it)
        {
            int target = -1;
            Action clear = () => { foreach (var r in rows) { r.BorderBrush = Ui.Line; r.BorderThickness = new Thickness(0, 0, 0, 1); } };
            grip.MouseLeftButtonDown += (o, e) => { grip.CaptureMouse(); holder.Opacity = 0.5; e.Handled = true; };
            grip.MouseMove += (o, e) =>
            {
                if (!grip.IsMouseCaptured) return;
                double y = e.GetPosition(list).Y, acc = 0;
                target = rows.Count;
                for (int i = 0; i < rows.Count; i++)
                {
                    if (y < acc + rows[i].ActualHeight / 2) { target = i; break; }
                    acc += rows[i].ActualHeight;
                }
                clear();
                var mark = rows[Math.Min(target, rows.Count - 1)];
                mark.BorderBrush = Ui.AccentBrush;
                mark.BorderThickness = target < rows.Count ? new Thickness(0, 2, 0, 0) : new Thickness(0, 0, 0, 2);
            };
            grip.MouseLeftButtonUp += (o, e) =>
            {
                grip.ReleaseMouseCapture(); holder.Opacity = 1; clear();
                if (target >= 0) { Set.Items = Move(Set.Items, it, target); target = -1; Changed(); Render(); }
            };
        }

        /// <summary>Puts <paramref name="it"/> before the item that is now at <paramref name="index"/>.</summary>
        internal static ItemConfig[] Move(ItemConfig[] items, ItemConfig it, int index)
        {
            var l = items.ToList();
            int from = l.IndexOf(it);
            if (from < 0) return items;
            l.RemoveAt(from);
            if (index > from) index--;
            l.Insert(Math.Max(0, Math.Min(l.Count, index)), it);
            return l.ToArray();
        }

        private FrameworkElement Options(ItemConfig it, ItemDef def)
        {
            var sp = new StackPanel { Margin = new Thickness(37, 2, 12, 10) };
            Func<string, FrameworkElement, FrameworkElement> line = (n, c) =>
            {
                var d = new DockPanel { Margin = new Thickness(0, 3, 0, 3) };
                var t = Ui.Text(n, Ui.Soft, 12); t.Width = 92;
                DockPanel.SetDock(t, Dock.Left);
                d.Children.Add(t); d.Children.Add(c);
                return d;
            };
            if (it.Type != "prayer" && it.Type != "disks")
                sp.Children.Add(line("Name on bar", Ui.Input(it.Label ?? def.Label, v => { it.Label = v == def.Label ? null : v; Changed(); Render(); })));
            sp.Children.Add(line("Dot colour", Ui.Swatches(DotPalette, it.Color ?? def.Color, c => { it.Color = c; Changed(); Render(); }, 14)));
            switch (def.Option)
            {
                case ItemOption.Seconds:
                    sp.Children.Add(line("Format", AlignLeft(Ui.Segmented(new[] { "HH:mm", "HH:mm:ss" }, it.Value == "seconds" ? 1 : 0, i => { it.Value = i == 1 ? "seconds" : null; Changed(); }))));
                    break;
                case ItemOption.Countdown:
                    sp.Children.Add(line("Date", Ui.Input(it.Value, v => { it.Value = v; Changed(); })));
                    sp.Children.Add(Ui.Text("Write it as 2027-02-08 or 2027-02-08 18:00", Ui.Dim, 11, false, new Thickness(92, 0, 0, 0)));
                    break;
                case ItemOption.Text:
                    sp.Children.Add(line("Text", Ui.Input(it.Value, v => { it.Value = v; Changed(); })));
                    break;
                case ItemOption.Url:
                    sp.Children.Add(line("Local link", Ui.Input(it.Value, v => { it.Value = v; Changed(); })));
                    sp.Children.Add(line("JSON field", Ui.Input(it.Extra, v => { it.Extra = v; Changed(); })));
                    sp.Children.Add(Ui.Text("Only links on this PC or your home network, e.g. http://127.0.0.1:8000/status", Ui.Dim, 11, false, new Thickness(92, 0, 0, 0)));
                    break;
            }
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(92, 6, 0, 0) };
            var up = Ui.Button("Move up", () => { Set.Items = Move(Set.Items, it, Array.IndexOf(Set.Items, it) - 1); Changed(); Render(); });
            var down = Ui.Button("Move down", () => { Set.Items = Move(Set.Items, it, Array.IndexOf(Set.Items, it) + 2); Changed(); Render(); });
            var remove = Ui.Button("Remove", () => { Set.Items = Set.Items.Where(x => x != it).ToArray(); _open = null; Changed(); Render(); });
            foreach (var b in new[] { up, down, remove }) { b.Margin = new Thickness(0, 0, 6, 0); buttons.Children.Add(b); }
            sp.Children.Add(buttons);
            return sp;
        }

        private static FrameworkElement AlignLeft(FrameworkElement e) { e.HorizontalAlignment = HorizontalAlignment.Left; return e; }

        // ---------------------------------------------------------------- Add items

        private void Add(ItemDef def)
        {
            var existing = Set.Items.FirstOrDefault(i => i.Type == def.Type);
            if (existing != null && !def.Multi) { existing.On = true; Set.Items = Set.Items.ToArray(); }
            else
            {
                int n = 1; string id = def.Type;
                while (Set.Items.Any(i => i.Id == id)) id = def.Type + "-" + (++n);
                var it = new ItemConfig { Id = id, Type = def.Type };
                Set.Items = Set.Items.Concat(new[] { it }).ToArray();
                if (def.Option != ItemOption.None && def.Option != ItemOption.Seconds) { _tab = 0; _open = id; }
            }
            Changed(); Render();
            if (_open != null) _scroll.ScrollToBottom();
        }

        private void AddItems(Panel page)
        {
            Header(page, "Add items", "Press + to put it on your bar. Items marked \"web\" read from the internet, only while they are on.");
            foreach (var group in ItemCatalog.All.GroupBy(d => d.Group))
            {
                page.Children.Add(Ui.Section(group.Key));
                var grid = new System.Windows.Controls.Primitives.UniformGrid { Columns = 3, Margin = new Thickness(-4, 0, -4, 0) };
                foreach (var d in group)
                {
                    var def = d;
                    bool used = !def.Multi && Set.Items.Any(i => i.Type == def.Type && i.On);
                    var head = new DockPanel();
                    var plus = new Border
                    {
                        Width = 19, Height = 19, CornerRadius = new CornerRadius(6), Background = used ? Ui.Raised : Ui.AccentBrush,
                        Child = Centered(Ui.Text(used ? "✓" : "+", Brushes.White, used ? 11 : 14, true))
                    };
                    DockPanel.SetDock(plus, Dock.Right);
                    head.Children.Add(plus);
                    var dot = new Ellipse { Width = 7, Height = 7, Fill = Theme.Hex(def.Color), Margin = new Thickness(0, 0, 6, 0) };
                    DockPanel.SetDock(dot, Dock.Left);
                    head.Children.Add(dot);
                    head.Children.Add(Ui.Text(def.Name, Ui.Ink, 12.5, true));
                    var body = new StackPanel();
                    body.Children.Add(head);
                    var desc = Ui.Text(def.Desc + (def.Online ? " · web" : ""), Ui.Dim, 11.5, false, new Thickness(0, 3, 0, 0));
                    desc.TextWrapping = TextWrapping.Wrap;
                    body.Children.Add(desc);
                    var tile = new Border
                    {
                        Height = 66, Margin = new Thickness(4), Padding = new Thickness(9, 7, 8, 6), CornerRadius = new CornerRadius(11),
                        Background = Ui.CardBack, BorderBrush = Ui.Line, BorderThickness = new Thickness(1), Child = body
                    };
                    if (!used) Ui.Clickable(tile, () => Add(def));
                    grid.Children.Add(tile);
                }
                page.Children.Add(grid);
            }
        }

        // ---------------------------------------------------------------- Look

        private void Look(Panel page)
        {
            Header(page, "Look", "Make the bar yours.");
            var themes = new System.Windows.Controls.Primitives.UniformGrid { Columns = 3, Margin = new Thickness(-4, 0, -4, 0) };
            foreach (var th in Theme.All)
            {
                var t = th;
                var sp = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
                sp.Children.Add(new Border { Width = 70, Height = 12, CornerRadius = new CornerRadius(6), Background = Theme.Brush(t.Sep), Margin = new Thickness(0, 0, 0, 5) });
                var name = Ui.Text(t.Name, Theme.Brush(t.Value), 11.5); name.HorizontalAlignment = HorizontalAlignment.Center;
                sp.Children.Add(name);
                var tile = new Border
                {
                    Height = 50, Margin = new Thickness(4), CornerRadius = new CornerRadius(11), Background = Theme.Brush(t.Back), Child = sp,
                    BorderThickness = new Thickness(t.Name == Set.Theme ? 2 : 1), BorderBrush = t.Name == Set.Theme ? Ui.AccentBrush : Ui.Line
                };
                Ui.Clickable(tile, () => { Set.Theme = t.Name; Changed(); Render(); });
                themes.Children.Add(tile);
            }
            page.Children.Add(themes);
            page.Children.Add(Ui.Section("Accent colour"));
            page.Children.Add(Ui.Swatches(Accents, Set.Accent, c => { Set.Accent = c; Changed(); Render(); }));

            page.Children.Add(Ui.Section("Shape"));
            var positions = new[] { "TopLeft", "TopCentre", "TopRight", "Bottom" };
            var dots = new[] { "Both", "Dots", "Labels" };
            page.Children.Add(Ui.Card(
                Ui.Row("Size", Ui.Slider(80, 150, Set.Size, v => v + "%", v => { Set.Size = v; Changed(); })),
                Ui.Row("Opacity", Ui.Slider(0, 100, Set.OpacityPct, v => v + "%", v => { Set.OpacityPct = v; Changed(); })),
                Ui.Row("Roundness", Ui.Slider(0, 100, Set.Roundness, v => v + "%", v => { Set.Roundness = v; Changed(); })),
                Ui.Row("Spacing", Ui.Slider(4, 20, Set.Spacing, v => v.ToString(CultureInfo.InvariantCulture), v => { Set.Spacing = v; Changed(); })),
                Ui.Row("Glass blur", Ui.Toggle(Set.Acrylic, v => { Set.Acrylic = v; Changed(); })),
                Ui.Row("Position", Ui.Segmented(new[] { "Top left", "Top centre", "Top right", "Bottom" }, Math.Max(0, Array.IndexOf(positions, Set.Position)), i => { Set.Position = positions[i]; Changed(); })),
                Ui.Row("Dots and labels", Ui.Segmented(dots, Math.Max(0, Array.IndexOf(dots, Set.DotsLabels)), i => { Set.DotsLabels = dots[i]; Changed(); }))));
        }

        // ---------------------------------------------------------------- Screens

        private void Screens(Panel page)
        {
            Header(page, "Screens", "Click a screen to show or hide the bar on it.");
            var mons = Win32.GetMonitors().OrderBy(m => m.X).ToList();
            var strip = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 14, 0, 14) };
            double biggest = mons.Count == 0 ? 1920 : mons.Max(m => Math.Max(m.W, m.H));
            var numbers = mons.ToDictionary(m => m.Device, m => new string(m.Device.Where(char.IsDigit).ToArray()));
            foreach (var mon in mons)
            {
                var m = mon;
                bool off = Set.ScreenMode(m.Device, m.Portrait) == "Off";
                var g = new Grid();
                if (!off) g.Children.Add(new Border { Height = 5, CornerRadius = new CornerRadius(3), Background = Theme.Hex("#aab6d8"), Margin = new Thickness(12, 5, 12, 0), VerticalAlignment = VerticalAlignment.Top });
                g.Children.Add(Centered(Ui.Text(numbers[m.Device], off ? Ui.Dim : Ui.Ink, 20, true)));
                var box = new Border
                {
                    Width = 160 * m.W / biggest, Height = 160 * m.H / biggest, MinWidth = 44, Margin = new Thickness(7, 0, 7, 0), CornerRadius = new CornerRadius(7),
                    BorderThickness = new Thickness(2), BorderBrush = off ? Ui.Track : Ui.AccentBrush, Background = off ? Brushes.Transparent : Ui.AccentSoft,
                    VerticalAlignment = VerticalAlignment.Bottom, Child = g
                };
                Ui.Clickable(box, () => { Set.SetScreenMode(m.Device, off ? (m.Portrait ? "Small" : "Full") : "Off"); Changed(); Render(); });
                strip.Children.Add(box);
            }
            page.Children.Add(Ui.Card(strip));
            page.Children.Add(Ui.Section("What each screen shows"));
            var modes = new[] { "Full", "Small", "Off" };
            page.Children.Add(Ui.Card(mons.Select(m => (UIElement)Ui.Row(
                "Screen " + numbers[m.Device] + "  " + m.W + "×" + m.H + (m.Primary ? "  (main)" : m.Portrait ? "  (portrait)" : ""),
                Ui.Segmented(modes, Math.Max(0, Array.IndexOf(modes, Set.ScreenMode(m.Device, m.Portrait))), i => { Set.SetScreenMode(m.Device, modes[i]); Changed(); Render(); }))).ToArray()));
            page.Children.Add(Ui.Text("Small shows only CPU, RAM, the GPUs and the next prayer.", Ui.Dim, 11.5, false, new Thickness(2, 5, 0, 0)));
            page.Children.Add(Ui.Section("Behaviour"));
            page.Children.Add(Ui.Card(
                Ui.Row("Hide while a game or video is full screen", Ui.Toggle(Set.HideOnFullscreen, v => { Set.HideOnFullscreen = v; Changed(); })),
                Ui.Row("Clicks pass through the bar", Ui.Toggle(Set.ClickThrough, v => { Set.ClickThrough = v; Changed(); }), "Off: clicking the bar opens these settings")));
        }

        // ---------------------------------------------------------------- Prayer

        private void Prayer(Panel page)
        {
            Header(page, "Prayer", Set.City + ", Morocco. Worked out on this PC, no internet.");
            var prayer = Set.Items.FirstOrDefault(i => i.Type == "prayer");
            var colors = new[] { "GreenGold", "Blue", "White" };
            var preview = Ui.Button("Preview", _host.PreviewGlow);
            page.Children.Add(Ui.Card(
                Ui.Row("Show the next prayer on the bar", Ui.Toggle(prayer != null && prayer.On, v =>
                {
                    if (prayer == null) { if (v) Set.Items = Set.Items.Concat(new[] { prayer = new ItemConfig { Id = "prayer", Type = "prayer" } }).ToArray(); }
                    else prayer.On = v;
                    Changed();
                })),
                Ui.Row("Glow around the screens at prayer time", Ui.Toggle(Set.PrayerGlow, v => { Set.PrayerGlow = v; Changed(); })),
                Ui.Row("Play a soft chime", Ui.Toggle(Set.PrayerSound, v => { Set.PrayerSound = v; if (v) Chime.Play(); Changed(); })),
                Ui.Row("Glow lasts", Ui.Slider(15, 180, Set.GlowSeconds, v => v + " s", v => { Set.GlowSeconds = v; Changed(); })),
                Ui.Row("Glow colour", Ui.Segmented(new[] { "Green gold", "Blue", "White" }, Math.Max(0, Array.IndexOf(colors, Set.GlowColor)), i => { Set.GlowColor = colors[i]; Changed(); })),
                Ui.Row("See it now", preview)));

            page.Children.Add(Ui.Section("City"));
            var chips = new WrapPanel();
            foreach (var city in Cities.All)
            {
                var c = city;
                var b = Ui.Button(c.Name, () => { Set.City = c.Name; Changed(); Render(); }, c.Name == Set.City);
                b.Margin = new Thickness(0, 0, 6, 6);
                chips.Children.Add(b);
            }
            page.Children.Add(chips);

            page.Children.Add(Ui.Section("Fine tune the minutes"));
            PrayerCalc.SetCity(Set.City);
            var today = PrayerCalc.Day(DateTime.UtcNow.Date, Set.PrayerAdjustMinutes);
            var rows = new List<UIElement>();
            for (int i = 0; i < 5; i++)
            {
                int k = i;
                var right = new StackPanel { Orientation = Orientation.Horizontal };
                var value = Ui.Text(Set.PrayerAdjustMinutes[k].ToString("+0;-0;0", CultureInfo.InvariantCulture) + " min", Ui.Ink, 12);
                value.Width = 56; value.TextAlignment = TextAlignment.Center;
                Action<int> step = d =>
                {
                    var a = (int[])Set.PrayerAdjustMinutes.Clone();
                    a[k] = Math.Max(-30, Math.Min(30, a[k] + d));
                    Set.PrayerAdjustMinutes = a;
                    Changed(); Render();
                };
                right.Children.Add(Ui.Button("−", () => step(-1)));
                right.Children.Add(value);
                right.Children.Add(Ui.Button("+", () => step(1)));
                string time = (today[k] + PrayerCalc.Offset(today[k])).ToString("HH:mm", CultureInfo.InvariantCulture);
                rows.Add(Ui.Row(PrayerCalc.PrayerNames[k] + "   " + time, right));
            }
            page.Children.Add(Ui.Card(rows.ToArray()));
        }

        // ---------------------------------------------------------------- General

        private void General(Panel page)
        {
            Header(page, "General", "PerfBar " + Version);
            var rates = new[] { 500, 1000, 2000 };
            page.Children.Add(Ui.Card(
                Ui.Row("Show the bar", Ui.Toggle(Set.Visible, v => { Set.Visible = v; Changed(); }), "Also: left-click the tray icon"),
                Ui.Row("Start with Windows", Ui.Toggle(Set.StartWithWindows, _host.SetAutostart)),
                Ui.Row("Refresh every", Ui.Segmented(new[] { "0.5 s", "1 s", "2 s" }, Math.Max(0, Array.IndexOf(rates, Set.RefreshMs)), i => { Set.RefreshMs = rates[i]; Changed(); }))));

            var last = _host.Last;
            if (last == null) return;
            page.Children.Add(Ui.Section("Right now"));
            var rows = new List<UIElement>
            {
                Ui.Row("Memory", Ui.Text(string.Format(CultureInfo.InvariantCulture, "{0:F1} / {1:F1} GB", last.RamUsedGb, last.RamTotalGb), Ui.Soft)),
            };
            if (_host.Gpus != null) for (int i = 0; i < _host.Gpus.Count && i < 2; i++) rows.Add(Ui.Row("GPU " + (i + 1), Ui.Text(_host.Gpus[i].Name, Ui.Soft)));
            if (last.TokensReady) rows.Add(Ui.Row("All-time tokens", Ui.Text(last.Tokens.ToString("N0", CultureInfo.InvariantCulture), Ui.Soft)));
            page.Children.Add(Ui.Card(rows.ToArray()));
            page.Children.Add(Ui.Section("Nexa trades"));
            page.Children.Add(Ui.Card(last.Trades == null
                ? new UIElement[] { Ui.Row("Nexa Terminal v2 is not running", null) }
                : last.Trades.Lines().Select(l => (UIElement)Ui.Row(l.Split(':')[0], Ui.Text(l.Substring(l.IndexOf(':') + 1).Trim(), Ui.Soft))).ToArray()));
        }
    }
}
