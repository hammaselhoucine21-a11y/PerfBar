using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shapes;

namespace PerfBar.Ui
{
    /// <summary>The few controls of the settings window, built in code so they match the dark glass look.</summary>
    internal static class Ui
    {
        public static Color Accent = Color.FromRgb(0x4f, 0x7d, 0xff);
        public static readonly Brush Ink = Theme.Hex("#eef0f5");
        public static readonly Brush Soft = Theme.Hex("#a7adbb");
        public static readonly Brush Dim = Theme.Hex("#858c9c");
        public static readonly Brush Line = Theme.Brush(Color.FromArgb(0x12, 255, 255, 255));
        public static readonly Brush CardBack = Theme.Brush(Color.FromArgb(0x0C, 255, 255, 255));
        public static readonly Brush Raised = Theme.Brush(Color.FromArgb(0x16, 255, 255, 255));
        public static readonly Brush Track = Theme.Hex("#3b3f4b");
        public static Brush AccentBrush { get { return Theme.Brush(Accent); } }
        public static Brush AccentSoft { get { return Theme.Brush(Color.FromArgb(0x30, Accent.R, Accent.G, Accent.B)); } }

        /// <summary>A slim dark scroll bar instead of the grey Windows one.</summary>
        public static Style ThinScrollBar()
        {
            const string xaml =
                "<Style xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='ScrollBar'>" +
                "<Setter Property='Width' Value='6'/><Setter Property='MinWidth' Value='6'/>" +
                "<Setter Property='Template'><Setter.Value><ControlTemplate TargetType='ScrollBar'>" +
                "<Track x:Name='PART_Track' IsDirectionReversed='True'><Track.Thumb><Thumb><Thumb.Template>" +
                "<ControlTemplate TargetType='Thumb'><Border CornerRadius='3' Background='#40FFFFFF'/></ControlTemplate>" +
                "</Thumb.Template></Thumb></Track.Thumb></Track></ControlTemplate></Setter.Value></Setter></Style>";
            return (Style)System.Windows.Markup.XamlReader.Parse(xaml);
        }

        public static TextBlock Text(string s, Brush b = null, double size = 13, bool bold = false, Thickness? m = null)
        {
            return new TextBlock
            {
                Text = s, Foreground = b ?? Ink, FontSize = size, FontWeight = bold ? FontWeights.SemiBold : FontWeights.Normal,
                Margin = m ?? new Thickness(0), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis
            };
        }

        public static Border Clickable(Border b, Action click)
        {
            b.Cursor = Cursors.Hand;
            b.MouseLeftButtonUp += delegate (object o, MouseButtonEventArgs e) { e.Handled = true; click(); };
            b.MouseEnter += delegate { b.Opacity = 0.85; };
            b.MouseLeave += delegate { b.Opacity = 1; };
            return b;
        }

        public static Border Button(string text, Action click, bool primary = false)
        {
            var b = new Border
            {
                Background = primary ? AccentBrush : Raised, CornerRadius = new CornerRadius(9), Padding = new Thickness(14, 6, 14, 6),
                Child = Text(text, primary ? Brushes.White : Ink, 12.5, true)
            };
            return Clickable(b, click);
        }

        public static Border Toggle(bool on, Action<bool> changed)
        {
            var knob = new Ellipse { Width = 14, Height = 14, Fill = Brushes.White, Margin = new Thickness(2) };
            var b = new Border { Width = 34, Height = 18, CornerRadius = new CornerRadius(9), Child = knob, VerticalAlignment = VerticalAlignment.Center };
            bool state = on;
            Action paint = () =>
            {
                b.Background = state ? AccentBrush : Track;
                knob.HorizontalAlignment = state ? HorizontalAlignment.Right : HorizontalAlignment.Left;
            };
            paint();
            return Clickable(b, () => { state = !state; paint(); changed(state); });
        }

        public static Border Segmented(string[] labels, int selected, Action<int> changed)
        {
            var sp = new StackPanel { Orientation = Orientation.Horizontal };
            var cells = new Border[labels.Length];
            Action<int> paint = sel =>
            {
                for (int i = 0; i < cells.Length; i++)
                {
                    cells[i].Background = i == sel ? AccentBrush : Brushes.Transparent;
                    ((TextBlock)cells[i].Child).Foreground = i == sel ? Brushes.White : Soft;
                }
            };
            for (int i = 0; i < labels.Length; i++)
            {
                int k = i;
                cells[i] = new Border { CornerRadius = new CornerRadius(7), Padding = new Thickness(10, 3, 10, 4), Child = Text(labels[i], Soft, 12) };
                Clickable(cells[i], () => { paint(k); changed(k); });
                sp.Children.Add(cells[i]);
            }
            paint(selected);
            return new Border { Background = Raised, CornerRadius = new CornerRadius(9), Padding = new Thickness(2), Child = sp, VerticalAlignment = VerticalAlignment.Center };
        }

        /// <summary>A horizontal slider with its value written on the right.</summary>
        public static FrameworkElement Slider(int min, int max, int value, Func<int, string> show, Action<int> changed)
        {
            const double width = 250;
            var canvas = new Canvas { Width = width, Height = 18, Background = Brushes.Transparent, Cursor = Cursors.Hand };
            var back = new Rectangle { Width = width, Height = 4, RadiusX = 2, RadiusY = 2, Fill = Track };
            var fill = new Rectangle { Height = 4, RadiusX = 2, RadiusY = 2, Fill = AccentBrush };
            var knob = new Ellipse { Width = 14, Height = 14, Fill = Brushes.White };
            Canvas.SetTop(back, 7); Canvas.SetTop(fill, 7); Canvas.SetTop(knob, 2);
            canvas.Children.Add(back); canvas.Children.Add(fill); canvas.Children.Add(knob);
            var label = Text("", Soft, 12);
            label.Width = 54; label.TextAlignment = TextAlignment.Right;
            int cur = value;
            Action paint = () =>
            {
                double f = (cur - min) / (double)(max - min);
                fill.Width = f * width;
                Canvas.SetLeft(knob, f * width - 7);
                label.Text = show(cur);
            };
            paint();
            Action<MouseEventArgs> move = e =>
            {
                double f = Math.Max(0, Math.Min(1, e.GetPosition(canvas).X / width));
                int v = (int)Math.Round(min + f * (max - min));
                if (v == cur) return;
                cur = v; paint(); changed(v);
            };
            canvas.MouseLeftButtonDown += (o, e) => { canvas.CaptureMouse(); move(e); e.Handled = true; };
            canvas.MouseMove += (o, e) => { if (canvas.IsMouseCaptured) move(e); };
            canvas.MouseLeftButtonUp += (o, e) => canvas.ReleaseMouseCapture();
            var sp = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            sp.Children.Add(canvas); sp.Children.Add(label);
            return sp;
        }

        /// <summary>Round colour dots; the chosen one has a white ring.</summary>
        public static FrameworkElement Swatches(string[] colors, string selected, Action<string> changed, double size = 22)
        {
            var wrap = new WrapPanel();
            foreach (var c in colors)
            {
                string hex = c;
                var ring = new Border
                {
                    CornerRadius = new CornerRadius(size), BorderThickness = new Thickness(2), Padding = new Thickness(2), Margin = new Thickness(0, 0, 4, 4),
                    BorderBrush = string.Equals(hex, selected, StringComparison.OrdinalIgnoreCase) ? Brushes.White : Brushes.Transparent,
                    Child = new Ellipse { Width = size, Height = size, Fill = Theme.Hex(hex) }, Background = Brushes.Transparent
                };
                Clickable(ring, () => changed(hex));
                wrap.Children.Add(ring);
            }
            return wrap;
        }

        public static TextBox Input(string value, Action<string> changed, double width = double.NaN)
        {
            var t = new TextBox
            {
                Text = value ?? "", Width = width, Background = Theme.Hex("#14161c"), Foreground = Ink, CaretBrush = Ink,
                BorderBrush = Raised, BorderThickness = new Thickness(1), Padding = new Thickness(6, 3, 6, 3), FontSize = 12.5,
                VerticalContentAlignment = VerticalAlignment.Center
            };
            string last = t.Text;
            Action commit = () => { if (t.Text != last) { last = t.Text; changed(t.Text); } };
            t.LostKeyboardFocus += delegate { commit(); };
            t.KeyDown += (o, e) => { if (e.Key == Key.Enter) commit(); };
            t.Unloaded += delegate { commit(); };
            return t;
        }

        /// <summary>A rounded box holding rows divided by hairlines.</summary>
        public static Border Card(params UIElement[] rows)
        {
            var sp = new StackPanel();
            for (int i = 0; i < rows.Length; i++)
                sp.Children.Add(new Border { BorderBrush = Line, BorderThickness = new Thickness(0, 0, 0, i == rows.Length - 1 ? 0 : 1), Child = rows[i] });
            return new Border { Background = CardBack, BorderBrush = Line, BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(12), Child = sp };
        }

        /// <summary>Name on the left, a control on the right.</summary>
        public static FrameworkElement Row(string name, FrameworkElement control, string hint = null)
        {
            var d = new DockPanel { Margin = new Thickness(12, 7, 12, 7), MinHeight = 24, LastChildFill = true };
            if (control != null) { DockPanel.SetDock(control, Dock.Right); d.Children.Add(control); }
            var left = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            left.Children.Add(Text(name, Ink, 13, true));
            if (hint != null) left.Children.Add(Text(hint, Dim, 11.5));
            d.Children.Add(left);
            return d;
        }

        public static TextBlock Section(string s) { return Text(s.ToUpperInvariant(), Dim, 11, false, new Thickness(2, 12, 0, 6)); }
    }
}
