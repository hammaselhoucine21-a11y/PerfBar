using System;
using PerfBar.Native;

namespace PerfBar.Metrics
{
    /// <summary>CPU % like Task Manager: \Processor Information(_Total)\% Processor Utility (clamped to 100).</summary>
    internal sealed class CpuSource
    {
        private readonly PdhQuery _q;
        private readonly IntPtr _counter;

        public CpuSource(PdhQuery q)
        {
            _q = q;
            _counter = q.Add(@"\Processor Information(_Total)\% Processor Utility");
            if (_counter == IntPtr.Zero)
                _counter = q.Add(@"\Processor(_Total)\% Processor Time");
        }

        public double Read()
        {
            double v;
            if (!_q.TryValue(_counter, out v)) return 0;
            return Math.Max(0, Math.Min(100, v));
        }
    }
}
