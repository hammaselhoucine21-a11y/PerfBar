using System;
using System.Collections.Generic;
using System.Text.Json;

namespace PerfBar.Metrics
{
    /// <summary>
    /// Checks for TradesSource.Parse / ParseHome and the text rules. Run with <c>PerfBar.exe --test-trades</c>
    /// (writes %TEMP%\perfbar_trades_test.txt, exit code 0 = all passed). There is no separate test project.
    /// </summary>
    internal static class TradesTests
    {
        public static List<string> Run()
        {
            var fail = new List<string>();
            Action<bool, string> check = (ok, name) => { if (!ok) fail.Add(name); };

            // 1. full new JSON
            var t = TradesSource.Parse("{\"grand_total_trades\":1906123456,\"runs\":{\"total\":4012345},\"screener\":{\"trades\":1800000000,\"indexing\":false},\"backtest\":{\"trades\":140705,\"exam\":106774,\"dev\":33931},\"claims\":{\"trades\":67220},\"old_lab\":{\"trades\":5000},\"paper\":{\"taken\":64,\"net_r\":12.94},\"demo\":{\"trades\":12,\"net_r\":1.1},\"total\":208001,\"line\":\"short\",\"updated_utc\":\"2026-12-20T00:53:37Z\"}");
            check(t != null, "full: parsed");
            if (t != null)
            {
                check(t.GrandTotal == 1906123456 && t.Runs == 4012345 && t.Screener == 1800000000 && t.Exam == 106774 && t.Dev == 33931 && t.Claims == 67220 && t.OldLab == 5000 && t.Paper == 64 && t.Demo == 12, "full: counts");
                check(t.Full() == "1.906B · 4.0M tests", "full: bar text: " + t.Full());
                check(t.Compact() == "1.906B", "full: compact: " + t.Compact());
                check(t.Full().IndexOf("Paper") < 0 && t.Full().IndexOf("Demo") < 0, "full: no Paper or Demo in the bar text");
                var lines = t.Lines();
                check(lines.Length == 9 && lines[0].StartsWith("Loose screen") && lines[1].StartsWith("Exams") && lines[2].StartsWith("Dev runs") && lines[3].StartsWith("Claim checks")
                      && lines[4].StartsWith("Old lab") && lines[5].StartsWith("Paper") && lines[6].StartsWith("Demo") && lines[7].StartsWith("Tests run") && lines[8] == "Updated: 2026-12-20T00:53:37Z", "full: tooltip lines");
                check(lines[0] == "Loose screen: 1,800,000,000", "full: tooltip number: " + lines[0]);
            }

            // 2. grand_total_trades missing -> total; runs missing -> only the big number
            t = TradesSource.Parse("{\"total\":208001,\"backtest\":{\"trades\":140705},\"paper\":{\"taken\":64}}");
            check(t != null && t.Full() == "208.0K" && t.Compact() == "208.0K", "no grand total: uses total: " + (t == null ? "null" : t.Full()));
            check(t != null && !t.Runs.HasValue && !t.Demo.HasValue && t.Lines()[6] == "Demo: unknown", "missing fields are unknown, not 0");

            // 3. runs only / nothing known
            t = TradesSource.Parse("{\"runs\":{\"total\":4000000}}");
            check(t != null && t.Full() == "4.0M tests", "runs only: " + (t == null ? "null" : t.Full()));
            check(new TradesInfo().Full() == "–" && new TradesInfo().Compact() == "–", "nothing known: dash");

            // 4. indexing (inside screener, or at the top level) -> "..."
            t = TradesSource.Parse("{\"grand_total_trades\":5,\"screener\":{\"indexing\":true}}");
            check(t != null && t.Indexing && t.Full() == "…" && t.Compact() == "…", "screener.indexing true: dots");
            t = TradesSource.Parse("{\"total\":5,\"indexing\":true}");
            check(t != null && t.Indexing && t.Full() == "…", "top-level indexing true: dots");
            t = TradesSource.Parse("{\"total\":5,\"indexing\":false}");
            check(t != null && !t.Indexing && t.Full() == "5", "indexing false: normal text");

            // 5. short form
            check(TradesInfo.Short(1906000000) == "1.906B" && TradesInfo.Short(4012345) == "4.0M" && TradesInfo.Short(208001) == "208.0K" && TradesInfo.Short(999) == "999" && TradesInfo.Short(0) == "0", "short form K / M / B");

            // 6. wrong types ignored; nothing usable -> null (caller tries the fallback); bad JSON throws
            t = TradesSource.Parse("{\"paper\":{\"taken\":\"seven\"},\"total\":9}");
            check(t != null && !t.Paper.HasValue && t.Total == 9, "wrong type: unknown, not 0");
            check(TradesSource.Parse("{}") == null, "empty object -> null");
            check(TradesSource.Parse("[]") == null, "array -> null");
            check(TradesSource.Parse("{\"line\":\"x\",\"updated_utc\":\"y\"}") == null, "no counts -> null");
            bool threw = false; try { TradesSource.Parse("not json"); } catch (JsonException) { threw = true; }
            check(threw, "bad JSON throws JsonException");

            // 7. fallback /api/t/home
            t = TradesSource.ParseHome("{\"now\":\"x\",\"version\":2,\"counter\":{\"trades_simulated\":106774,\"strategies_tested\":80}}");
            check(t != null && t.Backtest == 106774 && t.FromFallback, "home: backtest from counter.trades_simulated");
            check(t != null && !t.Paper.HasValue && !t.Demo.HasValue && !t.Claims.HasValue && !t.GrandTotal.HasValue && !t.Runs.HasValue, "home: everything else unknown");
            check(t != null && t.Full() == "106.8K" && t.Compact() == "106.8K", "home: text is the backtest count: " + (t == null ? "null" : t.Full()));
            check(TradesSource.ParseHome("{\"counter\":{}}") == null, "home: no trades_simulated -> null");
            check(TradesSource.ParseHome("{}") == null, "home: no counter -> null");
            return fail;
        }
    }
}
