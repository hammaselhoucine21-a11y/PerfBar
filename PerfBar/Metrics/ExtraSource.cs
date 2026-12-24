using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using PerfBar.Native;

namespace PerfBar.Metrics
{
    /// <summary>Text of every optional item that is switched on, by item id.</summary>
    internal sealed class ExtraValues
    {
        public Dictionary<string, string> Text = new Dictionary<string, string>();
        public string Get(string id) { string v; return Text.TryGetValue(id, out v) ? v : "…"; }
    }

    /// <summary>
    /// Reads the optional items. Only what is switched on is read, so an unused item costs nothing. Web items are fetched in
    /// the background (read only, GET) every few minutes and shown from the cache.
    /// </summary>
    internal sealed class ExtraSource : IDisposable
    {
        private sealed class Web
        {
            public string Value = "…";
            public DateTime Next = DateTime.MinValue;
            public bool Busy;
        }

        private readonly Settings _set;
        private readonly HttpClient _http = new HttpClient { Timeout = TimeSpan.FromSeconds(8) };
        private readonly Dictionary<string, Web> _web = new Dictionary<string, Web>();
        private readonly IntPtr _perf;
        private readonly Nvml _nvml = new Nvml();
        private double _down, _up;
        private readonly Stopwatch _netClock = Stopwatch.StartNew();
        private double _lastNet;
        private Dictionary<int, TimeSpan> _cpuTimes = new Dictionary<int, TimeSpan>();
        private DateTime _topAt = DateTime.MinValue, _topStamp = DateTime.MinValue;
        private string _top = "…";
        private double _baseMhz;

        public ExtraSource(PdhQuery q, Settings set)
        {
            _set = set;
            _perf = q.Add(@"\Processor Information(_Total)\% Processor Performance");
            _http.DefaultRequestHeaders.UserAgent.ParseAdd("PerfBar/2.0");
            _q = q;
            try
            {
                using (var k = Microsoft.Win32.Registry.LocalMachine.OpenSubKey(@"HARDWARE\DESCRIPTION\System\CentralProcessor\0"))
                    _baseMhz = Convert.ToDouble(k.GetValue("~MHz"), CultureInfo.InvariantCulture);
            }
            catch { }
        }

        private readonly PdhQuery _q;

        public ExtraValues Read(Snapshot s)
        {
            var v = new ExtraValues();
            double now = _netClock.Elapsed.TotalSeconds;
            double dt = now - _lastNet; _lastNet = now;
            if (dt > 0 && dt < 30) { _down += s.DownBps * dt; _up += s.UpBps * dt; }

            var items = _set == null ? null : _set.Items;
            if (items == null) return v;
            foreach (var it in items)
            {
                var def = ItemCatalog.Find(it.Type);
                if (!it.On || def == null || def.Core) continue;
                try { v.Text[it.Id] = Value(it, s); }
                catch { v.Text[it.Id] = "–"; }
            }
            return v;
        }

        private static string F(double v, string fmt) { return v.ToString(fmt, CultureInfo.InvariantCulture); }

        private string Value(ItemConfig it, Snapshot s)
        {
            var now = DateTime.Now;
            switch (it.Type)
            {
                case "clock": return F2(now, it.Value == "seconds" ? "HH:mm:ss" : "HH:mm");
                case "date": return F2(now, "ddd d MMM");
                case "hijri": return Hijri(now);
                case "ramadan": return Ramadan(now);
                case "sunrise": return PrayerCalc.NextSun(DateTime.UtcNow);
                case "countdown": return Countdown(it.Value, now);
                case "uptime":
                    var up = TimeSpan.FromMilliseconds(Environment.TickCount64);
                    return up.Days > 0 ? up.Days + "d " + up.Hours + "h" : up.Hours + "h " + up.Minutes.ToString("00") + "m";
                case "cpuclock":
                    double pct;
                    return _q.TryValue(_perf, out pct) && _baseMhz > 0 ? F(_baseMhz * pct / 100.0 / 1000.0, "0.00") + " GHz" : "–";
                case "ramgb": return F(s.RamUsedGb, "0.0") + " / " + F(s.RamTotalGb, "0") + " GB";
                case "top": return Top();
                case "procs": return Process.GetProcesses().Length.ToString(CultureInfo.InvariantCulture);
                case "gputemp": return Gpu(g => g.Temp.HasValue ? g.Temp + "°" : null);
                case "gpumem": return Gpu(g => g.MemUsed.HasValue ? F(g.MemUsed.Value / 1073741824.0, "0.0") + "G" : null);
                case "gpupower": return Gpu(g => g.Watts.HasValue ? F(g.Watts.Value, "0") + "W" : null);
                case "gpufan": return Gpu(g => g.Fan.HasValue ? g.Fan + "%" : null);
                case "diskfree":
                    return string.Join("  ", DriveInfo.GetDrives().Where(d => d.DriveType == DriveType.Fixed && d.IsReady)
                        .Select(d => d.Name.Substring(0, 2) + " " + Size(d.AvailableFreeSpace)));
                case "battery":
                    var p = System.Windows.Forms.SystemInformation.PowerStatus;
                    if (p.BatteryChargeStatus == System.Windows.Forms.BatteryChargeStatus.NoSystemBattery) return "none";
                    return F(p.BatteryLifePercent * 100, "0") + "%" + (p.PowerLineStatus == System.Windows.Forms.PowerLineStatus.Online ? " ⚡" : "");
                case "ip": return LocalIp();
                case "datatoday": return "↓ " + Size((long)_down) + "  ↑ " + Size((long)_up);
                case "text": return string.IsNullOrWhiteSpace(it.Value) ? "Your text" : it.Value;
                case "ping": return Cached("ping", 10, PingAsync);
                case "weather":
                    var c = Cities.Find(_set.City) ?? Cities.All[0];
                    return Cached("weather:" + c.Name, 600, async () =>
                    {
                        var j = await Json("https://api.open-meteo.com/v1/forecast?latitude=" + F(c.Lat, "0.0000") + "&longitude=" + F(c.Lon, "0.0000") + "&current=temperature_2m");
                        return F(j.GetProperty("current").GetProperty("temperature_2m").GetDouble(), "0") + "° " + c.Name;
                    });
                case "btc": return Coin("BTC");
                case "eth": return Coin("ETH");
                case "gold": return Coin("PAXG");
                case "usdmad":
                    return Cached("usdmad", 3600, async () =>
                    {
                        var j = await Json("https://open.er-api.com/v6/latest/USD");
                        return F(j.GetProperty("rates").GetProperty("MAD").GetDouble(), "0.00");
                    });
                case "custom": return Custom(it);
                default: return "–";
            }
        }

        private static string F2(DateTime d, string f) { return d.ToString(f, CultureInfo.InvariantCulture); }

        public static string Size(long bytes)
        {
            if (bytes >= 1099511627776L) return F(bytes / 1099511627776.0, "0.0") + "T";
            if (bytes >= 1073741824L) return F(bytes / 1073741824.0, "0") + "G";
            if (bytes >= 1048576L) return F(bytes / 1048576.0, "0") + "M";
            return F(bytes / 1024.0, "0") + "K";
        }

        private static readonly string[] HijriMonths =
        {
            "Muharram", "Safar", "Rabi I", "Rabi II", "Jumada I", "Jumada II", "Rajab", "Shaban", "Ramadan", "Shawwal", "Dhul Qadah", "Dhul Hijjah"
        };

        internal static string Hijri(DateTime now)
        {
            var c = new UmAlQuraCalendar();
            return c.GetDayOfMonth(now) + " " + HijriMonths[c.GetMonth(now) - 1] + " " + c.GetYear(now);
        }

        internal static string Ramadan(DateTime now)
        {
            var c = new UmAlQuraCalendar();
            int y = c.GetYear(now), m = c.GetMonth(now);
            if (m == 9) return "day " + c.GetDayOfMonth(now);
            if (m > 9) y++;
            var start = c.ToDateTime(y, 9, 1, 0, 0, 0, 0);
            return "in " + (int)Math.Ceiling((start - now.Date).TotalDays) + " days";
        }

        internal static string Countdown(string date, DateTime now)
        {
            DateTime t;
            if (!DateTime.TryParseExact(date, new[] { "yyyy-MM-dd", "yyyy-MM-dd HH:mm" }, CultureInfo.InvariantCulture, DateTimeStyles.None, out t)) return "set a date";
            var d = t - now;
            if (d.TotalSeconds <= 0) return "now";
            return d.TotalDays >= 1 ? (int)d.TotalDays + "d " + d.Hours + "h" : d.Hours + "h " + d.Minutes.ToString("00") + "m";
        }

        private string Gpu(Func<NvGpu, string> pick)
        {
            var parts = _nvml.Read().Select(pick).Where(x => x != null).ToArray();
            return parts.Length == 0 ? "–" : string.Join(" · ", parts);
        }

        private string Top()
        {
            // the process list is heavy: look every 3 seconds
            if (DateTime.UtcNow < _topAt) return _top;
            _topAt = DateTime.UtcNow.AddSeconds(3);
            double wall = (DateTime.UtcNow - _topStamp).TotalMilliseconds;
            _topStamp = DateTime.UtcNow;
            var cur = new Dictionary<int, TimeSpan>();
            string best = null; double bestPct = 0;
            foreach (var p in Process.GetProcesses())
            {
                try
                {
                    if (p.Id == 0) continue;
                    var t = p.TotalProcessorTime; cur[p.Id] = t;
                    TimeSpan old;
                    if (_cpuTimes.TryGetValue(p.Id, out old))
                    {
                        double pct = (t - old).TotalMilliseconds / wall / Environment.ProcessorCount * 100;
                        if (pct > bestPct) { bestPct = pct; best = p.ProcessName; }
                    }
                }
                catch { }
                finally { p.Dispose(); }
            }
            _cpuTimes = cur;
            _top = best == null ? "…" : (best.Length > 16 ? best.Substring(0, 16) : best) + " " + F(bestPct, "0") + "%";
            return _top;
        }

        private static string LocalIp()
        {
            foreach (var n in NetworkInterface.GetAllNetworkInterfaces())
            {
                if (n.OperationalStatus != OperationalStatus.Up || n.NetworkInterfaceType == NetworkInterfaceType.Loopback) continue;
                var p = n.GetIPProperties();
                if (p.GatewayAddresses.Count == 0) continue;
                var a = p.UnicastAddresses.FirstOrDefault(u => u.Address.AddressFamily == AddressFamily.InterNetwork);
                if (a != null) return a.Address.ToString();
            }
            return "–";
        }

        private string Cached(string key, int seconds, Func<Task<string>> fetch)
        {
            Web w;
            lock (_web) { if (!_web.TryGetValue(key, out w)) _web[key] = w = new Web(); }
            if (!w.Busy && DateTime.UtcNow >= w.Next)
            {
                w.Busy = true;
                w.Next = DateTime.UtcNow.AddSeconds(seconds);
                Task.Run(async () =>
                {
                    try { w.Value = await fetch(); }
                    catch { w.Value = "–"; }
                    finally { w.Busy = false; }
                });
            }
            return w.Value;
        }

        private async Task<JsonElement> Json(string url)
        {
            using (var doc = JsonDocument.Parse(await _http.GetStringAsync(url)))
                return doc.RootElement.Clone();
        }

        private string Coin(string symbol)
        {
            return Cached("coin:" + symbol, 60, async () =>
            {
                var j = await Json("https://api.coinbase.com/v2/prices/" + symbol + "-USD/spot");
                double p = double.Parse(j.GetProperty("data").GetProperty("amount").GetString(), CultureInfo.InvariantCulture);
                return "$" + F(p, "#,0");
            });
        }

        private static async Task<string> PingAsync()
        {
            using (var p = new Ping())
            {
                var r = await p.SendPingAsync("1.1.1.1", 3000);
                return r.Status == IPStatus.Success ? r.RoundtripTime + " ms" : "–";
            }
        }

        /// <summary>A number or text from a local link: Value = URL (http on this PC or home network only), Extra = field path such as "data.total".</summary>
        private string Custom(ItemConfig it)
        {
            Uri u;
            if (string.IsNullOrWhiteSpace(it.Value)) return "set a link";
            if (!Uri.TryCreate(it.Value, UriKind.Absolute, out u) || !IsLocal(u)) return "local links only";
            string field = it.Extra;
            return Cached("custom:" + it.Value + "|" + field, 30, async () =>
            {
                string body = await _http.GetStringAsync(u);
                return Pick(body, field);
            });
        }

        internal static bool IsLocal(Uri u)
        {
            if (u.Scheme != Uri.UriSchemeHttp && u.Scheme != Uri.UriSchemeHttps) return false;
            if (u.IsLoopback) return true;
            var h = u.Host;
            if (h.EndsWith(".local", StringComparison.OrdinalIgnoreCase)) return true;
            System.Net.IPAddress ip;
            if (!System.Net.IPAddress.TryParse(h, out ip) || ip.AddressFamily != AddressFamily.InterNetwork) return false;
            var b = ip.GetAddressBytes();
            return b[0] == 10 || (b[0] == 192 && b[1] == 168) || (b[0] == 172 && b[1] >= 16 && b[1] < 32);
        }

        internal static string Pick(string body, string field)
        {
            string result = body.Trim();
            if (!string.IsNullOrWhiteSpace(field))
            {
                using (var doc = JsonDocument.Parse(body))
                {
                    var e = doc.RootElement;
                    foreach (var part in field.Split('.'))
                        if (e.ValueKind != JsonValueKind.Object || !e.TryGetProperty(part, out e)) return "–";
                    result = e.ValueKind == JsonValueKind.String ? e.GetString() : e.ToString();
                }
            }
            return result.Length > 24 ? result.Substring(0, 24) : result;
        }

        public void Dispose() { _http.Dispose(); }
    }

    internal sealed class NvGpu
    {
        public int? Temp, Fan;
        public double? Watts;
        public ulong? MemUsed;
    }

    /// <summary>NVIDIA's management library (ships with the driver). Silent no-op on PCs without it.</summary>
    internal sealed class Nvml
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct Mem { public ulong Total, Free, Used; }

        [DllImport("nvml.dll")] private static extern int nvmlInit_v2();
        [DllImport("nvml.dll")] private static extern int nvmlDeviceGetCount_v2(out uint count);
        [DllImport("nvml.dll")] private static extern int nvmlDeviceGetHandleByIndex_v2(uint index, out IntPtr device);
        [DllImport("nvml.dll")] private static extern int nvmlDeviceGetTemperature(IntPtr device, int sensor, out uint temp);
        [DllImport("nvml.dll")] private static extern int nvmlDeviceGetFanSpeed(IntPtr device, out uint speed);
        [DllImport("nvml.dll")] private static extern int nvmlDeviceGetPowerUsage(IntPtr device, out uint milliwatts);
        [DllImport("nvml.dll")] private static extern int nvmlDeviceGetMemoryInfo(IntPtr device, out Mem memory);

        private bool? _ok;

        public List<NvGpu> Read()
        {
            var l = new List<NvGpu>();
            try
            {
                if (_ok == null) _ok = nvmlInit_v2() == 0;
                uint n;
                if (_ok != true || nvmlDeviceGetCount_v2(out n) != 0) return l;
                for (uint i = 0; i < n; i++)
                {
                    IntPtr d; uint u; Mem m;
                    if (nvmlDeviceGetHandleByIndex_v2(i, out d) != 0) continue;
                    var g = new NvGpu();
                    if (nvmlDeviceGetTemperature(d, 0, out u) == 0) g.Temp = (int)u;
                    if (nvmlDeviceGetFanSpeed(d, out u) == 0) g.Fan = (int)u;
                    if (nvmlDeviceGetPowerUsage(d, out u) == 0) g.Watts = u / 1000.0;
                    if (nvmlDeviceGetMemoryInfo(d, out m) == 0) g.MemUsed = m.Used;
                    l.Add(g);
                }
            }
            catch { _ok = false; }
            return l;
        }
    }
}
