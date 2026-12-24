using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace PerfBar.Native
{
    internal sealed class GpuAdapter
    {
        public string Name;
        public ulong Luid;           // (High << 32) | Low, same value as the luid_0x..._0x... part of GPU Engine counters
        public ulong DedicatedMemory;
        public uint VendorId;
        public bool IsSoftware;
    }

    /// <summary>Adapter names + LUIDs through DXGI (IDXGIFactory1::EnumAdapters1), no third-party package.</summary>
    internal static class Dxgi
    {
        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct DXGI_ADAPTER_DESC1
        {
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description;
            public uint VendorId, DeviceId, SubSysId, Revision;
            public UIntPtr DedicatedVideoMemory, DedicatedSystemMemory, SharedSystemMemory;
            public uint LuidLow;
            public int LuidHigh;
            public uint Flags;
        }

        [ComImport, Guid("770aae78-f26f-4dba-a829-253c83d1b387"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IDXGIFactory1
        {
            // IDXGIObject
            void SetPrivateData(); void SetPrivateDataInterface(); void GetPrivateData(); void GetParent();
            // IDXGIFactory
            [PreserveSig] int EnumAdapters(uint index, out IntPtr adapter);
            void MakeWindowAssociation(); void GetWindowAssociation(); void CreateSwapChain(); void CreateSoftwareAdapter();
            // IDXGIFactory1
            [PreserveSig] int EnumAdapters1(uint index, [MarshalAs(UnmanagedType.Interface)] out IDXGIAdapter1 adapter);
            [PreserveSig] int IsCurrent();
        }

        [ComImport, Guid("29038f61-3839-4626-91fd-086879011a05"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IDXGIAdapter1
        {
            // IDXGIObject
            void SetPrivateData(); void SetPrivateDataInterface(); void GetPrivateData(); void GetParent();
            // IDXGIAdapter
            void EnumOutputs(); void GetDesc(); void CheckInterfaceSupport();
            // IDXGIAdapter1
            [PreserveSig] int GetDesc1(out DXGI_ADAPTER_DESC1 desc);
        }

        [DllImport("dxgi.dll")]
        private static extern int CreateDXGIFactory1(ref Guid riid, [MarshalAs(UnmanagedType.Interface)] out IDXGIFactory1 factory);

        public static List<GpuAdapter> Enumerate()
        {
            var list = new List<GpuAdapter>();
            try
            {
                Guid iid = typeof(IDXGIFactory1).GUID;
                IDXGIFactory1 factory;
                if (CreateDXGIFactory1(ref iid, out factory) != 0 || factory == null) return list;
                try
                {
                    for (uint i = 0; ; i++)
                    {
                        IDXGIAdapter1 adapter;
                        if (factory.EnumAdapters1(i, out adapter) != 0 || adapter == null) break;
                        try
                        {
                            DXGI_ADAPTER_DESC1 d;
                            if (adapter.GetDesc1(out d) == 0)
                            {
                                list.Add(new GpuAdapter
                                {
                                    Name = d.Description,
                                    Luid = ((ulong)(uint)d.LuidHigh << 32) | d.LuidLow,
                                    DedicatedMemory = d.DedicatedVideoMemory.ToUInt64(),
                                    VendorId = d.VendorId,
                                    IsSoftware = (d.Flags & 2) != 0 || d.VendorId == 0x1414   // "Microsoft Basic Render Driver"
                                });
                            }
                        }
                        finally { Marshal.ReleaseComObject(adapter); }
                    }
                }
                finally { Marshal.ReleaseComObject(factory); }
            }
            catch { }
            return list;
        }
    }
}
