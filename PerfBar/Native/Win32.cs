using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace PerfBar.Native
{
    [StructLayout(LayoutKind.Sequential)]
    internal struct RECT { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    internal struct MONITORINFO
    {
        public int cbSize; public RECT rcMonitor; public RECT rcWork; public uint dwFlags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string szDevice;     // MONITORINFOEX: monitor name
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct MEMORYSTATUSEX
    {
        public uint dwLength;
        public uint dwMemoryLoad;
        public ulong ullTotalPhys, ullAvailPhys, ullTotalPageFile, ullAvailPageFile, ullTotalVirtual, ullAvailVirtual, ullAvailExtendedVirtual;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct AccentPolicy { public int AccentState; public int AccentFlags; public uint GradientColor; public int AnimationId; }

    [StructLayout(LayoutKind.Sequential)]
    internal struct WindowCompositionAttributeData { public int Attribute; public IntPtr Data; public int SizeOfData; }

    internal sealed class MonitorInfo
    {
        public IntPtr Handle;
        public int X, Y, W, H;      // physical pixels
        public int WorkBottom;      // lower edge of the area above the taskbar
        public uint Dpi;            // effective DPI of that monitor
        public string Device;       // stable name such as \\.\DISPLAY1 (used by the per-screen on/off list)
        public bool Primary;
        public bool Portrait { get { return H > W; } }
        /// <summary>"Screen 2 - 1080x1920 (portrait)" as the tray menu shows it; the number matches Windows' Display settings.</summary>
        public string Label
        {
            get
            {
                string d = Device ?? "";
                int i = d.Length; while (i > 0 && char.IsDigit(d[i - 1])) i--;
                string num = i < d.Length ? d.Substring(i) : "?";
                return "Screen " + num + "  " + W + "\u00D7" + H + (Portrait ? " portrait" : "") + (Primary ? "  main" : "");
            }
        }
        public string Key { get { return X + "," + Y + "," + W + "," + H + "," + Dpi; } }
    }

    internal static class Win32
    {
        public const int GWL_EXSTYLE = -20;
        public const long WS_EX_TOPMOST = 0x8;
        public const long WS_EX_TRANSPARENT = 0x20;
        public const long WS_EX_TOOLWINDOW = 0x80;
        public const long WS_EX_LAYERED = 0x80000;
        public const long WS_EX_NOACTIVATE = 0x08000000;

        public static readonly IntPtr HWND_TOPMOST = new IntPtr(-1);
        public const uint SWP_NOSIZE = 0x1, SWP_NOMOVE = 0x2, SWP_NOACTIVATE = 0x10, SWP_SHOWWINDOW = 0x40;

        public const int ACCENT_DISABLED = 0;
        public const int ACCENT_ENABLE_ACRYLICBLURBEHIND = 4;
        public const int WCA_ACCENT_POLICY = 19;

        [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")]
        public static extern IntPtr GetWindowLongPtr(IntPtr hWnd, int nIndex);

        [DllImport("user32.dll", EntryPoint = "SetWindowLongPtrW")]
        public static extern IntPtr SetWindowLongPtr(IntPtr hWnd, int nIndex, IntPtr dwNewLong);

        [DllImport("user32.dll")]
        public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int x, int y, int cx, int cy, uint flags);

        [DllImport("user32.dll")]
        public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);

        [DllImport("user32.dll")]
        public static extern int SetWindowRgn(IntPtr hWnd, IntPtr hRgn, bool redraw);

        [DllImport("gdi32.dll")]
        public static extern IntPtr CreateRoundRectRgn(int l, int t, int r, int b, int w, int h);

        [DllImport("user32.dll")]
        private static extern int SetWindowCompositionAttribute(IntPtr hWnd, ref WindowCompositionAttributeData data);

        [DllImport("kernel32.dll")]
        public static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX status);

        [DllImport("user32.dll")]
        public static extern bool DestroyIcon(IntPtr hIcon);

        [DllImport("kernel32.dll")]
        private static extern bool SetProcessWorkingSetSize(IntPtr process, IntPtr min, IntPtr max);

        [DllImport("kernel32.dll")]
        private static extern IntPtr GetCurrentProcess();

        [DllImport("user32.dll")]
        public static extern IntPtr GetForegroundWindow();

        [DllImport("user32.dll")]
        private static extern bool IsZoomed(IntPtr hWnd);

        [DllImport("user32.dll")]
        private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetClassName(IntPtr hWnd, System.Text.StringBuilder name, int max);

        /// <summary>The monitor rectangle covered by a full-screen foreground window of another program, if any.</summary>
        public static bool FullscreenRect(out RECT r)
        {
            r = new RECT();
            IntPtr h = GetForegroundWindow();
            // a maximized window also covers the whole screen when the taskbar auto-hides: that is not "full screen"
            if (h == IntPtr.Zero || IsZoomed(h) || !GetWindowRect(h, out r)) return false;
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            if (pid == (uint)Environment.ProcessId) return false;
            var name = new System.Text.StringBuilder(64);
            GetClassName(h, name, 64);
            string c = name.ToString();
            return c != "Progman" && c != "WorkerW" && c != "Shell_TrayWnd" && c != "XamlExplorerHostIslandWindow";
        }

        /// <summary>Compact the managed heap and hand unused pages back to Windows (keeps the Task Manager number small).</summary>
        public static void TrimMemory()
        {
            GC.Collect(2, GCCollectionMode.Forced, true, true);
            GC.WaitForPendingFinalizers();
            SetProcessWorkingSetSize(GetCurrentProcess(), new IntPtr(-1), new IntPtr(-1));
        }

        private delegate bool MonitorEnumProc(IntPtr hMonitor, IntPtr hdc, ref RECT rect, IntPtr data);

        [DllImport("user32.dll")]
        private static extern bool EnumDisplayMonitors(IntPtr hdc, IntPtr clip, MonitorEnumProc proc, IntPtr data);

        [DllImport("user32.dll", EntryPoint = "GetMonitorInfoW")]
        private static extern bool GetMonitorInfo(IntPtr hMonitor, ref MONITORINFO info);

        [DllImport("shcore.dll")]
        private static extern int GetDpiForMonitor(IntPtr hMonitor, int type, out uint dpiX, out uint dpiY);

        /// <summary>All attached monitors in physical pixels (the process is Per-Monitor DPI aware V2).</summary>
        public static List<MonitorInfo> GetMonitors()
        {
            var list = new List<MonitorInfo>();
            MonitorEnumProc proc = delegate (IntPtr hMon, IntPtr hdc, ref RECT r, IntPtr data)
            {
                var mi = new MONITORINFO { cbSize = Marshal.SizeOf(typeof(MONITORINFO)) };
                if (GetMonitorInfo(hMon, ref mi))
                {
                    uint dx = 96, dy = 96;
                    try { GetDpiForMonitor(hMon, 0, out dx, out dy); } catch { }
                    if (dx == 0) dx = 96;
                    list.Add(new MonitorInfo
                    {
                        Handle = hMon,
                        X = mi.rcMonitor.Left,
                        Y = mi.rcMonitor.Top,
                        W = mi.rcMonitor.Right - mi.rcMonitor.Left,
                        H = mi.rcMonitor.Bottom - mi.rcMonitor.Top,
                        Dpi = dx,
                        Device = mi.szDevice,
                        Primary = (mi.dwFlags & 1) != 0,
                        WorkBottom = mi.rcWork.Bottom
                    });
                }
                return true;
            };
            EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, proc, IntPtr.Zero);
            GC.KeepAlive(proc);
            return list;
        }

        /// <summary>Enable (state 4) or disable (state 0) the acrylic blur behind a window. Colour is AABBGGRR.</summary>
        public static void SetAccent(IntPtr hwnd, int state, uint abgr)
        {
            var accent = new AccentPolicy { AccentState = state, AccentFlags = 0, GradientColor = abgr, AnimationId = 0 };
            int size = Marshal.SizeOf(accent);
            IntPtr p = Marshal.AllocHGlobal(size);
            try
            {
                Marshal.StructureToPtr(accent, p, false);
                var data = new WindowCompositionAttributeData { Attribute = WCA_ACCENT_POLICY, Data = p, SizeOfData = size };
                SetWindowCompositionAttribute(hwnd, ref data);
            }
            finally { Marshal.FreeHGlobal(p); }
        }

        public static void AddExStyle(IntPtr hwnd, long flags)
        {
            long ex = GetWindowLongPtr(hwnd, GWL_EXSTYLE).ToInt64();
            SetWindowLongPtr(hwnd, GWL_EXSTYLE, new IntPtr(ex | flags));
        }
    }
}
