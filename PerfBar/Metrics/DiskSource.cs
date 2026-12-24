using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Text.RegularExpressions;
using PerfBar.Native;

namespace PerfBar.Metrics
{
    internal sealed class DiskValue
    {
        public string Letter;   // "C:"
        public double Pct;
    }

    /// <summary>
    /// Disk active time like Task Manager = 100 - \PhysicalDisk(*)\% Idle Time. Instances look like "0 C:" or "1 D: E:";
    /// every letter on a physical disk shows that disk's value. Only fixed drives, plus removable ones while plugged in.
    /// </summary>
    internal sealed class DiskSource
    {
        private static readonly Regex LetterRx = new Regex(@"[A-Za-z]:", RegexOptions.Compiled);

        private readonly PdhQuery _q;
        private readonly IntPtr _counter;
        private readonly Stopwatch _clock = Stopwatch.StartNew();
        private long _nextRefresh;
        private HashSet<string> _allowed = new HashSet<string>();

        public DiskSource(PdhQuery q)
        {
            _q = q;
            _counter = q.Add(@"\PhysicalDisk(*)\% Idle Time");
        }

        private void RefreshDrives()
        {
            var set = new HashSet<string>();
            try
            {
                foreach (var d in DriveInfo.GetDrives())
                {
                    if (d.DriveType == DriveType.Fixed || (d.DriveType == DriveType.Removable && d.IsReady))
                        set.Add(d.Name.Substring(0, 2).ToUpperInvariant());
                }
            }
            catch { }
            _allowed = set;
        }

        public List<DiskValue> Read()
        {
            long now = _clock.ElapsedTicks;
            if (now >= _nextRefresh) { RefreshDrives(); _nextRefresh = now + 5 * Stopwatch.Frequency; }

            var byLetter = new SortedDictionary<string, double>(StringComparer.Ordinal);
            foreach (var kv in _q.ReadArray(_counter))
            {
                if (kv.Key.StartsWith("_Total", StringComparison.OrdinalIgnoreCase)) continue;
                double active = Math.Max(0, Math.Min(100, 100.0 - kv.Value));
                foreach (Match m in LetterRx.Matches(kv.Key))
                {
                    string letter = m.Value.ToUpperInvariant();
                    if (_allowed.Contains(letter)) byLetter[letter] = active;
                }
            }

            var list = new List<DiskValue>();
            foreach (var kv in byLetter) list.Add(new DiskValue { Letter = kv.Key, Pct = kv.Value });
            return list;
        }
    }
}
