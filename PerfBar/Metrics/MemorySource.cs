using System;
using System.Runtime.InteropServices;
using PerfBar.Native;

namespace PerfBar.Metrics
{
    internal sealed class MemorySource
    {
        public void Read(out double pct, out double usedGb, out double totalGb)
        {
            var m = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX)) };
            if (!Win32.GlobalMemoryStatusEx(ref m)) { pct = usedGb = totalGb = 0; return; }
            pct = m.dwMemoryLoad;
            totalGb = m.ullTotalPhys / 1073741824.0;
            usedGb = (m.ullTotalPhys - m.ullAvailPhys) / 1073741824.0;
        }
    }
}
