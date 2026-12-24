using System;
using System.Collections.Generic;
using System.Threading;
using PerfBar.Native;

namespace PerfBar.Metrics
{
    internal sealed class Snapshot
    {
        public double Cpu;
        public double Ram, RamUsedGb, RamTotalGb;
        public List<GpuValue> Gpus = new List<GpuValue>();
        public double NetPct, DownBps, UpBps;
        public List<DiskValue> Disks = new List<DiskValue>();
        public long Tokens;              // all-time, like /status > Stats
        public bool TokensReady;
        public PrayerInfo Prayer;        // null when both prayer options are off
        public TradesInfo Trades;        // null = Nexa not reachable / fields missing -> "Trades –"
        public ExtraValues Extra = new ExtraValues();
    }

    /// <summary>One background timer reads every source once per tick (first PDH reading is thrown away in the constructor).</summary>
    internal sealed class Sampler : IDisposable
    {
        private readonly PdhQuery _q = new PdhQuery();
        private readonly CpuSource _cpu;
        private readonly MemorySource _mem = new MemorySource();
        private readonly GpuSource _gpu;
        private readonly NetworkSource _net = new NetworkSource();
        private readonly TokenSource _tokens = new TokenSource();
        private readonly DiskSource _disk;
        private readonly TradesSource _trades = new TradesSource();
        private readonly ExtraSource _extra;
        private readonly Settings _set;
        private readonly Timer _timer;
        private int _busy;
        private bool _disposed;

        public event Action<Snapshot> Updated;
        public IReadOnlyList<GpuAdapter> GpuAdapters { get { return _gpu.Adapters; } }

        public Sampler(int intervalMs, Settings set = null)
        {
            _set = set;
            _cpu = new CpuSource(_q);
            _gpu = new GpuSource(_q);
            _disk = new DiskSource(_q);
            _extra = new ExtraSource(_q, set);

            _q.Collect();          // prime: the first reading is always 0
            _net.Read();           // prime the byte counters
            _timer = new Timer(Tick, null, Math.Min(intervalMs, 700), intervalMs);
        }

        public void SetInterval(int ms)
        {
            if (!_disposed) _timer.Change(ms, ms);
        }

        private void Tick(object state)
        {
            if (_disposed || Interlocked.Exchange(ref _busy, 1) == 1) return;
            try
            {
                _q.Collect();
                var s = new Snapshot();
                try { s.Cpu = _cpu.Read(); } catch { }
                try { double p, u, t; _mem.Read(out p, out u, out t); s.Ram = p; s.RamUsedGb = u; s.RamTotalGb = t; } catch { }
                try { s.Gpus = _gpu.Read(); } catch { }
                try { _net.Read(); s.NetPct = _net.Pct; s.DownBps = _net.DownBps; s.UpBps = _net.UpBps; } catch { }
                try { s.Tokens = _tokens.Total; s.TokensReady = _tokens.HasData; } catch { }
                try { s.Disks = _disk.Read(); } catch { }
                s.Trades = _trades.Current;
                try { s.Extra = _extra.Read(s); } catch { }
                try { if (_set != null && (_set.PrayerGlow || _set.Has("prayer"))) s.Prayer = PrayerCalc.State(DateTime.UtcNow, _set.PrayerAdjustMinutes); } catch { }

                var h = Updated;
                if (h != null) h(s);
            }
            catch { }
            finally { Interlocked.Exchange(ref _busy, 0); }
        }

        public void Dispose()
        {
            _disposed = true;
            _timer.Dispose();
            _tokens.Dispose();
            _trades.Dispose();
            _extra.Dispose();
            Thread.Sleep(50);
            _q.Dispose();
        }
    }
}
