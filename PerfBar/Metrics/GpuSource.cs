using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text.RegularExpressions;
using PerfBar.Native;

namespace PerfBar.Metrics
{
    internal sealed class GpuValue
    {
        public string Name;
        public double Pct;
    }

    /// <summary>
    /// GPU % like Task Manager. Counter instances look like
    ///   pid_1234_luid_0x00000000_0x0000C1F2_phys_0_eng_0_engtype_3D
    /// Per GPU (LUID): add up Utilization Percentage over all processes for each physical engine, then take the MAX engine.
    /// </summary>
    internal sealed class GpuSource
    {
        private static readonly Regex InstanceRx = new Regex(
            @"luid_0x(?<hi>[0-9A-Fa-f]+)_0x(?<lo>[0-9A-Fa-f]+)_phys_(?<phys>\d+)_eng_(?<eng>\d+)_engtype_(?<type>.+)$",
            RegexOptions.Compiled);

        private readonly PdhQuery _q;
        private readonly IntPtr _counter;
        private readonly List<GpuAdapter> _adapters;     // real adapters in DXGI order
        private readonly HashSet<ulong> _seen = new HashSet<ulong>();

        public IReadOnlyList<GpuAdapter> Adapters { get { return _adapters; } }

        public GpuSource(PdhQuery q)
        {
            _q = q;
            _counter = q.Add(@"\GPU Engine(*)\Utilization Percentage");
            _adapters = new List<GpuAdapter>();

            // Which adapters really exist for the GPU counters? (DXGI can also list duplicate / virtual-display adapters.)
            var real = RealLuids();
            foreach (var a in Dxgi.Enumerate())
            {
                if (a.IsSoftware) continue;                       // ignore "Microsoft Basic Render Driver"
                if (real.Count > 0 && !real.Contains(a.Luid)) continue;
                _adapters.Add(a);
            }
        }

        private static HashSet<ulong> RealLuids()
        {
            var set = new HashSet<ulong>();
            try
            {
                using (var q = new PdhQuery())
                {
                    IntPtr c = q.Add(@"\GPU Adapter Memory(*)\Dedicated Usage");
                    q.Collect();
                    foreach (var kv in q.ReadArray(c))
                    {
                        var m = Regex.Match(kv.Key, @"luid_0x(?<hi>[0-9A-Fa-f]+)_0x(?<lo>[0-9A-Fa-f]+)");
                        if (!m.Success) continue;
                        set.Add((ulong.Parse(m.Groups["hi"].Value, NumberStyles.HexNumber, CultureInfo.InvariantCulture) << 32)
                              | ulong.Parse(m.Groups["lo"].Value, NumberStyles.HexNumber, CultureInfo.InvariantCulture));
                    }
                }
            }
            catch { }
            return set;
        }

        public List<GpuValue> Read()
        {
            var perEngine = new Dictionary<ulong, Dictionary<string, double>>();
            foreach (var kv in _q.ReadArray(_counter))
            {
                var m = InstanceRx.Match(kv.Key);
                if (!m.Success) continue;
                ulong luid = (ulong.Parse(m.Groups["hi"].Value, NumberStyles.HexNumber, CultureInfo.InvariantCulture) << 32)
                           | ulong.Parse(m.Groups["lo"].Value, NumberStyles.HexNumber, CultureInfo.InvariantCulture);
                string engine = m.Groups["phys"].Value + "/" + m.Groups["eng"].Value + "/" + m.Groups["type"].Value;

                Dictionary<string, double> engines;
                if (!perEngine.TryGetValue(luid, out engines)) perEngine[luid] = engines = new Dictionary<string, double>();
                double cur;
                engines.TryGetValue(engine, out cur);
                engines[engine] = cur + kv.Value;
                _seen.Add(luid);
            }

            var result = new List<GpuValue>();
            foreach (var a in _adapters)
            {
                // Skip adapters that never show up in the counters and have no real VRAM (virtual display drivers).
                if (!_seen.Contains(a.Luid) && a.DedicatedMemory < (256UL << 20)) continue;

                double max = 0;
                Dictionary<string, double> engines;
                if (perEngine.TryGetValue(a.Luid, out engines))
                    foreach (var e in engines.Values) if (e > max) max = e;

                result.Add(new GpuValue { Name = a.Name, Pct = Math.Max(0, Math.Min(100, max)) });
            }
            return result;
        }
    }
}
