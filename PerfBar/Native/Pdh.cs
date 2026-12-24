using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace PerfBar.Native
{
    /// <summary>Thin PDH wrapper: one query, English counter paths (works on any Windows language), wildcard instances.</summary>
    internal sealed class PdhQuery : IDisposable
    {
        private const uint PDH_FMT_DOUBLE = 0x200;
        private const uint PDH_FMT_NOCAP100 = 0x8000;
        private const uint PDH_MORE_DATA = 0x800007D2;
        private const uint Fmt = PDH_FMT_DOUBLE | PDH_FMT_NOCAP100;

        [StructLayout(LayoutKind.Explicit, Size = 16)]
        private struct PdhValue
        {
            [FieldOffset(0)] public uint CStatus;
            [FieldOffset(8)] public double Double;
        }

        [DllImport("pdh.dll", CharSet = CharSet.Unicode)]
        private static extern uint PdhOpenQueryW(string source, IntPtr user, out IntPtr query);

        [DllImport("pdh.dll", CharSet = CharSet.Unicode)]
        private static extern uint PdhAddEnglishCounterW(IntPtr query, string path, IntPtr user, out IntPtr counter);

        [DllImport("pdh.dll")]
        private static extern uint PdhCollectQueryData(IntPtr query);

        [DllImport("pdh.dll")]
        private static extern uint PdhCloseQuery(IntPtr query);

        [DllImport("pdh.dll")]
        private static extern uint PdhGetFormattedCounterValue(IntPtr counter, uint format, out uint type, out PdhValue value);

        [DllImport("pdh.dll")]
        private static extern uint PdhGetFormattedCounterArrayW(IntPtr counter, uint format, ref uint size, out uint count, IntPtr buffer);

        private IntPtr _query;
        private IntPtr _buffer = IntPtr.Zero;
        private uint _bufferSize;

        public PdhQuery()
        {
            if (PdhOpenQueryW(null, IntPtr.Zero, out _query) != 0)
                throw new InvalidOperationException("PdhOpenQuery failed");
        }

        /// <summary>Adds a counter. Returns IntPtr.Zero when the counter does not exist on this PC.</summary>
        public IntPtr Add(string path)
        {
            IntPtr c;
            return PdhAddEnglishCounterW(_query, path, IntPtr.Zero, out c) == 0 ? c : IntPtr.Zero;
        }

        public bool Collect() { return PdhCollectQueryData(_query) == 0; }

        public bool TryValue(IntPtr counter, out double value)
        {
            value = 0;
            if (counter == IntPtr.Zero) return false;
            uint type;
            PdhValue v;
            if (PdhGetFormattedCounterValue(counter, Fmt, out type, out v) != 0) return false;
            if (v.CStatus != 0 && v.CStatus != 1) return false;
            value = v.Double;
            return true;
        }

        /// <summary>Reads every instance of a wildcard counter, e.g. \GPU Engine(*)\Utilization Percentage.</summary>
        public List<KeyValuePair<string, double>> ReadArray(IntPtr counter)
        {
            var result = new List<KeyValuePair<string, double>>();
            if (counter == IntPtr.Zero) return result;

            for (int attempt = 0; attempt < 4; attempt++)
            {
                uint size = _bufferSize, count;
                uint r = PdhGetFormattedCounterArrayW(counter, Fmt, ref size, out count, _buffer);
                if (r == PDH_MORE_DATA)
                {
                    if (_buffer != IntPtr.Zero) Marshal.FreeHGlobal(_buffer);
                    _bufferSize = size + 4096;
                    _buffer = Marshal.AllocHGlobal((int)_bufferSize);
                    continue;
                }
                if (r != 0) return result;

                // PDH_FMT_COUNTERVALUE_ITEM_W on x64: name ptr (8) + CStatus (4, padded to 8) + double (8) = 24 bytes
                for (int i = 0; i < count; i++)
                {
                    IntPtr item = IntPtr.Add(_buffer, i * 24);
                    int status = Marshal.ReadInt32(item, 8);
                    if (status != 0 && status != 1) continue;
                    string name = Marshal.PtrToStringUni(Marshal.ReadIntPtr(item, 0));
                    double val = BitConverter.Int64BitsToDouble(Marshal.ReadInt64(item, 16));
                    if (name != null) result.Add(new KeyValuePair<string, double>(name, val));
                }
                return result;
            }
            return result;
        }

        public void Dispose()
        {
            if (_query != IntPtr.Zero) { PdhCloseQuery(_query); _query = IntPtr.Zero; }
            if (_buffer != IntPtr.Zero) { Marshal.FreeHGlobal(_buffer); _buffer = IntPtr.Zero; }
        }
    }
}
