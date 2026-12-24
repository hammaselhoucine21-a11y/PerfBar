using System;
using System.Collections.Generic;
using System.Globalization;
using System.Net;
using System.Net.Http;
using System.Text.Json;
using System.Threading;

namespace PerfBar.Metrics
{
    /// <summary>
    /// What the "Trades" segment shows: everything Nexa ever simulated or traded. Every field is optional:
    /// null means "not known" (for example the fallback source only knows one backtest count), never 0.
    /// </summary>
    internal sealed class TradesInfo
    {
        public long? GrandTotal;     // grand_total_trades: loose screen + exams + dev + claim checks + old lab + paper + demo
        public long? Total;          // total (older field, used when grand_total_trades is missing)
        public long? Runs;           // runs.total: backtest versions run ("tests")
        public long? Screener;       // screener.trades: loose screen
        public long? Exam;           // backtest.exam
        public long? Dev;            // backtest.dev
        public long? Backtest;       // backtest.trades (exam + dev); also the only count the fallback knows
        public long? Claims;         // claims.trades: claim checks
        public long? OldLab;         // old_lab.trades
        public long? Paper;          // paper.taken
        public long? Demo;           // demo.trades
        public bool Indexing;        // screener.indexing: true for about 10 s after the app starts
        public string Line;          // line (short text from Nexa)
        public string Updated;       // updated_utc
        public bool FromFallback;    // true when read from /api/t/home

        private static string N(long v) { return v.ToString("N0", CultureInfo.InvariantCulture); }

        /// <summary>1,906,123,456 -> "1.906B", 4,012,345 -> "4.0M", 208,001 -> "208.0K", 64 -> "64".</summary>
        public static string Short(long v)
        {
            double d = v;
            if (v >= 1000000000L) return (d / 1e9).ToString("0.000", CultureInfo.InvariantCulture) + "B";
            if (v >= 1000000L) return (d / 1e6).ToString("0.0", CultureInfo.InvariantCulture) + "M";
            if (v >= 1000L) return (d / 1e3).ToString("0.0", CultureInfo.InvariantCulture) + "K";
            return v.ToString(CultureInfo.InvariantCulture);
        }

        /// <summary>The big number: grand_total_trades, else total, else (fallback source) the backtest count.</summary>
        public long? Headline() { return GrandTotal ?? Total ?? Backtest; }

        /// <summary>Bar text after "Trades": "1.906B · 4.0M tests". "…" while the app is still indexing; "–" when nothing is known.</summary>
        public string Full()
        {
            if (Indexing) return "…";
            long? h = Headline();
            if (h.HasValue && Runs.HasValue) return Short(h.Value) + " · " + Short(Runs.Value) + " tests";
            if (h.HasValue) return Short(h.Value);
            if (Runs.HasValue) return Short(Runs.Value) + " tests";
            return "–";
        }

        /// <summary>Short form for narrow screens: only the big number.</summary>
        public string Compact()
        {
            if (Indexing) return "…";
            long? h = Headline();
            return h.HasValue ? Short(h.Value) : Runs.HasValue ? Short(Runs.Value) + " tests" : "–";
        }

        /// <summary>The tooltip: one line per count, then the update time. Unknown counts say "unknown".</summary>
        public string[] Lines()
        {
            Func<long?, string> f = v => v.HasValue ? N(v.Value) : "unknown";
            return new[]
            {
                "Loose screen: " + f(Screener),
                "Exams: " + f(Exam),
                "Dev runs: " + f(Dev),
                "Claim checks: " + f(Claims),
                "Old lab: " + f(OldLab),
                "Paper: " + f(Paper),
                "Demo: " + f(Demo),
                "Tests run: " + f(Runs),
                "Updated: " + (string.IsNullOrEmpty(Updated) ? (FromFallback ? "(counts from the home page only)" : "unknown") : Updated)
            };
        }
    }

    /// <summary>
    /// Reads the Nexa trade counts from Nexa Terminal v2, read only: one GET every 60 seconds (3 second timeout).
    /// Main source /api/t/trade-counts; if that gives a 404, bad JSON or no usable field, the one GET falls back to
    /// /api/t/home (counter.trades_simulated = backtest trades). Nothing else is ever sent. When the server is off
    /// (it only runs while the Nexa Terminal v2 app is open) <see cref="Current"/> is null until the next tick works.
    /// </summary>
    internal sealed class TradesSource : IDisposable
    {
        public const string Url = "http://127.0.0.1:8765/api/t/trade-counts";
        public const string FallbackUrl = "http://127.0.0.1:8765/api/t/home";
        private const int PeriodMs = 60000;

        private readonly HttpClient _http = new HttpClient { Timeout = TimeSpan.FromSeconds(3) };
        private readonly Timer _timer;
        private volatile TradesInfo _cur;
        private int _busy;

        public TradesInfo Current { get { return _cur; } }

        public TradesSource()
        {
            _timer = new Timer(delegate { Poll(); }, null, 1500, PeriodMs);
        }

        private void Poll()
        {
            if (Interlocked.Exchange(ref _busy, 1) == 1) return;
            try { _cur = Read(); }
            catch { _cur = null; }          // server off / timeout: "Trades –"
            finally { Interlocked.Exchange(ref _busy, 0); }
        }

        /// <summary>Main source first; any HTTP error status or unusable body moves on to the fallback. Connection errors and timeouts throw (server off).</summary>
        private TradesInfo Read()
        {
            TradesInfo t = null;
            using (var r = _http.GetAsync(Url).GetAwaiter().GetResult())
            {
                if (r.IsSuccessStatusCode)
                {
                    try { t = Parse(r.Content.ReadAsStringAsync().GetAwaiter().GetResult()); } catch (JsonException) { t = null; }
                }
            }
            if (t != null) return t;

            using (var r = _http.GetAsync(FallbackUrl).GetAwaiter().GetResult())
            {
                if (!r.IsSuccessStatusCode) return null;
                try { return ParseHome(r.Content.ReadAsStringAsync().GetAwaiter().GetResult()); } catch (JsonException) { return null; }
            }
        }

        private static long? Int(JsonElement parent, string name)
        {
            JsonElement v;
            if (parent.ValueKind != JsonValueKind.Object || !parent.TryGetProperty(name, out v) || v.ValueKind != JsonValueKind.Number) return null;
            long l; if (v.TryGetInt64(out l)) return l;
            double d; return v.TryGetDouble(out d) ? (long?)Math.Round(d) : null;
        }

        private static bool Bool(JsonElement parent, string name)
        {
            JsonElement v;
            return parent.ValueKind == JsonValueKind.Object && parent.TryGetProperty(name, out v) && v.ValueKind == JsonValueKind.True;
        }

        private static string Str(JsonElement parent, string name)
        {
            JsonElement v;
            return parent.ValueKind == JsonValueKind.Object && parent.TryGetProperty(name, out v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;
        }

        private static JsonElement Obj(JsonElement parent, string name)
        {
            JsonElement v;
            return parent.ValueKind == JsonValueKind.Object && parent.TryGetProperty(name, out v) ? v : default(JsonElement);
        }

        /// <summary>
        /// /api/t/trade-counts. Every field is optional. Returns null when no count at all can be read
        /// (the caller then tries the fallback). Throws JsonException on bad JSON.
        /// </summary>
        internal static TradesInfo Parse(string json)
        {
            using (var doc = JsonDocument.Parse(json))
            {
                var root = doc.RootElement;
                if (root.ValueKind != JsonValueKind.Object) return null;
                JsonElement bt = Obj(root, "backtest"), screener = Obj(root, "screener");
                var t = new TradesInfo
                {
                    GrandTotal = Int(root, "grand_total_trades"),
                    Total = Int(root, "total"),
                    Runs = Int(Obj(root, "runs"), "total"),
                    Screener = Int(screener, "trades"),
                    Exam = Int(bt, "exam"),
                    Dev = Int(bt, "dev"),
                    Backtest = Int(bt, "trades"),
                    Claims = Int(Obj(root, "claims"), "trades"),
                    OldLab = Int(Obj(root, "old_lab"), "trades"),
                    Paper = Int(Obj(root, "paper"), "taken"),
                    Demo = Int(Obj(root, "demo"), "trades"),
                    Indexing = Bool(screener, "indexing") || Bool(root, "indexing"),
                    Line = Str(root, "line"),
                    Updated = Str(root, "updated_utc")
                };
                bool any = t.GrandTotal.HasValue || t.Total.HasValue || t.Runs.HasValue || t.Screener.HasValue || t.Exam.HasValue || t.Dev.HasValue ||
                           t.Backtest.HasValue || t.Claims.HasValue || t.OldLab.HasValue || t.Paper.HasValue || t.Demo.HasValue;
                return any ? t : null;
            }
        }

        /// <summary>/api/t/home: counter.trades_simulated is the backtest count; paper, demo and claims stay unknown.</summary>
        internal static TradesInfo ParseHome(string json)
        {
            using (var doc = JsonDocument.Parse(json))
            {
                long? bt = Int(Obj(doc.RootElement, "counter"), "trades_simulated");
                return bt.HasValue ? new TradesInfo { Backtest = bt, FromFallback = true } : null;
            }
        }

        public void Dispose()
        {
            _timer.Dispose();
            _http.Dispose();
        }
    }
}
