using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Windows;
using System.Windows.Threading;
using Microsoft.Win32;
using PerfBar.Metrics;
using PerfBar.Native;

namespace PerfBar
{
    public partial class App : Application, Ui.ISettingsHost
    {
        private Mutex _mutex;
        private EventWaitHandle _openSignal;
        private Settings _settings;
        private Sampler _sampler;
        private TrayIcon _tray;
        private Snapshot _last;
        private Ui.SettingsWindow _window;
        private readonly GlowController _glow = new GlowController();
        private string _lastGlowKey = "";
        private readonly List<BarWindow> _windows = new List<BarWindow>();
        private string _layoutKey = "";
        private DispatcherTimer _topTimer, _debounce, _trimTimer, _apply;

        private const string SignalName = @"Local\PerfBar.OpenSettings";

        protected override void OnStartup(StartupEventArgs e)
        {
            base.OnStartup(e);
            var args = new List<string>(e.Args);

            if (args.Contains("--selftest")) { SelfTest(); return; }
            if (args.Contains("--test-trades") || args.Contains("--test"))
            {
                var failed = TradesTests.Run();
                failed.AddRange(SettingsTests.Run());
                File.WriteAllText(Path.Combine(Path.GetTempPath(), "perfbar_trades_test.txt"),
                    failed.Count == 0 ? "PASS" : "FAIL\r\n" + string.Join("\r\n", failed));
                Shutdown(failed.Count == 0 ? 0 : 1);
                return;
            }

            if (args.Contains("--shots"))
            {
                int at = args.IndexOf("--shots");
                Shots.Render(at + 1 < args.Count ? args[at + 1] : Path.GetTempPath());
                Shutdown();
                return;
            }

            bool created;
            _mutex = new Mutex(true, @"Local\PerfBar.SingleInstance", out created);
            if (!created)
            {
                // already running: a second start (the Desktop icon) opens its settings window
                if (!args.Contains("--autostart"))
                    try { using (var e2 = EventWaitHandle.OpenExisting(SignalName)) e2.Set(); } catch { }
                Shutdown();
                return;
            }

            try { Process.GetCurrentProcess().PriorityClass = ProcessPriorityClass.BelowNormal; } catch { }

            _settings = Settings.Load();
            _settings.StartWithWindows = Autostart.IsEnabled();
            _settings.Save();   // creates %APPDATA%\PerfBar\settings.json on first run

            if (args.Contains("--autostart"))
            {
                // at logon: give Explorer / the display drivers a few seconds to settle
                var wait = new DispatcherTimer { Interval = TimeSpan.FromSeconds(4) };
                wait.Tick += delegate { wait.Stop(); Start(); };
                wait.Start();
            }
            else Start();

            if (args.Contains("--glow-test"))
            {
                var t = new DispatcherTimer { Interval = TimeSpan.FromSeconds(6) };
                t.Tick += delegate { t.Stop(); PreviewGlow(); };
                t.Start();
            }
        }

        private void Start()
        {
            ApplyGlobals();
            _sampler = new Sampler(_settings.RefreshMs, _settings);
            _sampler.Updated += OnSample;

            _tray = new TrayIcon(_settings);
            _tray.OpenSettings += () => OpenSettings();
            _tray.ToggleVisible += ToggleVisible;
            _tray.AutostartChanged += SetAutostart;
            _tray.Changed += delegate { Apply(); if (_window != null) _window.Render(); };
            _tray.PreviewGlow += PreviewGlow;
            _tray.ExitRequested += Quit;
            _glow.Started += delegate { foreach (var w in _windows) w.KeepOnTop(); };   // pill stays above the glow

            _openSignal = new EventWaitHandle(false, EventResetMode.AutoReset, SignalName);
            ThreadPool.RegisterWaitForSingleObject(_openSignal, delegate { Dispatcher.BeginInvoke(new Action(() => OpenSettings())); }, null, -1, false);

            SystemEvents.DisplaySettingsChanged += OnDisplayChanged;
            SystemEvents.PowerModeChanged += OnPowerChanged;

            _debounce = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(1200) };
            _debounce.Tick += delegate { _debounce.Stop(); RebuildWindows(); };

            _apply = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(120) };
            _apply.Tick += delegate
            {
                _apply.Stop();
                _settings.Save();
                ApplyGlobals();
                _sampler.SetInterval(_settings.RefreshMs);
                if (!_settings.PrayerGlow) _glow.Stop();
                RebuildWindows();
            };

            // keep above other topmost windows, step aside for full-screen programs, notice monitor changes we got no event for
            _topTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            _topTimer.Tick += delegate
            {
                if (_last != null && LayoutKey() != _layoutKey) { RebuildWindows(); return; }
                CheckFullscreen();
                foreach (var w in _windows) w.KeepOnTop();
            };
            _topTimer.Start();

            // keep the memory footprint small (Task Manager shows the working set): trim every 10 s
            _trimTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(10) };
            _trimTimer.Tick += delegate { if (_window == null) Win32.TrimMemory(); };
            _trimTimer.Start();
        }

        /// <summary>Settings that live in static places.</summary>
        private void ApplyGlobals()
        {
            PrayerCalc.SetCity(_settings.City);
            GlowWindow.Scheme = _settings.GlowColor;
        }

        private void OpenSettings()
        {
            if (_window != null)
            {
                _window.WindowState = WindowState.Normal;
                _window.Activate();
                return;
            }
            _window = new Ui.SettingsWindow(this);
            _window.Closed += delegate { _window = null; _settings.Save(); };
            _window.Show();
            _window.Activate();
        }

        // ---------------------------------------------------------------- ISettingsHost

        Settings Ui.ISettingsHost.Settings { get { return _settings; } }
        Snapshot Ui.ISettingsHost.Last { get { return _last; } }
        IReadOnlyList<GpuAdapter> Ui.ISettingsHost.Gpus { get { return _sampler == null ? null : _sampler.GpuAdapters; } }
        void Ui.ISettingsHost.PreviewGlow() { PreviewGlow(); }
        void Ui.ISettingsHost.Quit() { Quit(); }

        /// <summary>Save and redraw, a moment later (a dragged slider calls this many times a second).</summary>
        public void Apply() { _apply.Stop(); _apply.Start(); }

        public void SetAutostart(bool on)
        {
            Autostart.Set(on);
            _settings.StartWithWindows = on;
            _settings.Save();
        }

        private void OnSample(Snapshot s)
        {
            Dispatcher.BeginInvoke(new Action(delegate
            {
                bool first = _last == null;
                _last = s;
                if (_tray != null) _tray.Update(s);
                if (first) RebuildWindows();
                else foreach (var w in _windows) w.Update(s);
                CheckPrayerGlow(s);
            }));
        }

        /// <summary>Glow once per prayer: when the prayer time has just passed (first 90 seconds).</summary>
        private void CheckPrayerGlow(Snapshot s)
        {
            var p = s.Prayer;
            if (p == null || p.Kind != PrayerKind.Now || (!_settings.PrayerGlow && !_settings.PrayerSound)) return;
            if (p.Since > TimeSpan.FromSeconds(90) || p.Key == _lastGlowKey) return;
            _lastGlowKey = p.Key;
            if (_settings.PrayerSound) Ui.Chime.Play();
            if (_settings.PrayerGlow) _glow.Start(p, _settings.GlowSeconds);
        }

        /// <summary>"Preview": show the glow now with the next prayer's details.</summary>
        private void PreviewGlow()
        {
            ApplyGlobals();
            var p = PrayerCalc.State(DateTime.UtcNow, _settings.PrayerAdjustMinutes);
            if (p != null) _glow.Start(p, 15);
        }

        private void CheckFullscreen()
        {
            RECT r;
            bool full = false;
            if (_settings.HideOnFullscreen) full = Win32.FullscreenRect(out r); else r = new RECT();
            foreach (var w in _windows)
            {
                var m = w.Monitor;
                w.Suppress(full && r.Left <= m.X && r.Top <= m.Y && r.Right >= m.X + m.W && r.Bottom >= m.Y + m.H);
            }
        }

        private static string LayoutKey()
        {
            var sb = new StringBuilder();
            foreach (var m in Win32.GetMonitors()) sb.Append(m.Key).Append(';');
            return sb.ToString();
        }

        private void RebuildWindows()
        {
            foreach (var w in _windows) { try { w.Close(); } catch { } }
            _windows.Clear();
            _layoutKey = LayoutKey();
            if (_last == null) return;

            foreach (var m in Win32.GetMonitors())
            {
                if (_settings.ScreenMode(m.Device, m.Portrait) == "Off") continue;
                var w = new BarWindow(m, _settings, _last);
                w.Clicked += OpenSettings;
                _windows.Add(w);
                if (_settings.Visible) w.Show();
            }
        }

        private void ToggleVisible()
        {
            if (_glow.Active) { _glow.Stop(); return; }      // a click on the tray icon dismisses the prayer glow
            _settings.Visible = !_settings.Visible;
            _settings.Save();
            foreach (var w in _windows)
            {
                if (_settings.Visible && !w.Suppressed) { w.Show(); w.KeepOnTop(); } else w.Hide();
            }
            if (_window != null) _window.Render();
        }

        private void OnDisplayChanged(object sender, EventArgs e)
        {
            Dispatcher.BeginInvoke(new Action(delegate { _debounce.Stop(); _debounce.Start(); }));
        }

        private void OnPowerChanged(object sender, PowerModeChangedEventArgs e)
        {
            if (e.Mode == PowerModes.Resume) OnDisplayChanged(sender, e);
        }

        private void Quit()
        {
            SystemEvents.DisplaySettingsChanged -= OnDisplayChanged;
            SystemEvents.PowerModeChanged -= OnPowerChanged;
            if (_topTimer != null) _topTimer.Stop();
            if (_trimTimer != null) _trimTimer.Stop();
            if (_apply != null) _apply.Stop();
            if (_window != null) _window.Close();
            if (_openSignal != null) _openSignal.Dispose();
            _glow.Stop();
            if (_sampler != null) _sampler.Dispose();
            foreach (var w in _windows) { try { w.Close(); } catch { } }
            _windows.Clear();
            if (_tray != null) _tray.Dispose();
            if (_mutex != null) { try { _mutex.ReleaseMutex(); } catch { } }
            Shutdown();
        }

        /// <summary>--selftest: write a few readings to %TEMP%\perfbar_selftest.txt and exit (used to compare against Task Manager).</summary>
        private void SelfTest()
        {
            var sb = new StringBuilder();
            var done = new ManualResetEventSlim();
            int n = 0;
            foreach (var m in Win32.GetMonitors()) sb.AppendLine("SCREEN " + m.Device + " | " + m.Label);
            var all = Settings.Fresh();
            all.Items = ItemCatalog.All.Select(d => new ItemConfig { Id = d.Type, Type = d.Type, Value = d.Type == "countdown" ? "2030-01-01" : d.Type == "custom" ? "http://127.0.0.1:8765/api/t/trade-counts" : null, Extra = d.Type == "custom" ? "total" : null }).ToArray();
            var s = new Sampler(1000, all);
            sb.AppendLine("GPU adapters: " + string.Join(" | ", System.Linq.Enumerable.Select(s.GpuAdapters, a => a.Name + " luid=0x" + a.Luid.ToString("X") + " vram=" + (a.DedicatedMemory >> 20) + "MB")));
            s.Updated += delegate (Snapshot x)
            {
                var ci = CultureInfo.InvariantCulture;
                sb.AppendLine(string.Format(ci, "CPU {0:F1} | RAM {1:F1} ({2:F1}/{3:F1} GB) | GPU {4} | NET {5:F1}% down {6:F0} B/s up {7:F0} B/s | TOKENS {8} (ready={9})",
                    x.Cpu, x.Ram, x.RamUsedGb, x.RamTotalGb,
                    string.Join(", ", System.Linq.Enumerable.Select(x.Gpus, g => g.Name + "=" + g.Pct.ToString("F1", ci))),
                    x.NetPct, x.DownBps, x.UpBps, x.Tokens.ToString("N0", ci), x.TokensReady));
                if (x.Prayer != null)
                    sb.AppendLine("PRAYER next=" + x.Prayer.Name + " " + x.Prayer.Local.ToString("HH:mm", ci) + " kind=" + x.Prayer.Kind + " in=" + PrayerCalc.FormatRemaining(x.Prayer.Remaining) + " | " + x.Prayer.DayLine);
                if (n == 4) sb.AppendLine(string.Join("\r\n", x.Extra.Text.Select(k => "ITEM " + k.Key + " = " + k.Value)));
                if (++n >= 5) done.Set();
            };
            done.Wait(15000);
            s.Dispose();
            File.WriteAllText(Path.Combine(Path.GetTempPath(), "perfbar_selftest.txt"), sb.ToString());
            Shutdown();
        }
    }
}
