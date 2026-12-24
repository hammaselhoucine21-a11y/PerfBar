using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Net.NetworkInformation;

namespace PerfBar.Metrics
{
    /// <summary>
    /// Network speeds and NET %. Only real, connected adapters are counted (no loopback, tunnels, Hyper-V/VM/VPN adapters),
    /// otherwise the same traffic would be added twice.
    /// NET % = max(down, up) bits/s / link speed of the busiest adapter (what Task Manager shows for Ethernet / Wi-Fi).
    /// </summary>
    internal sealed class NetworkSource
    {
        private sealed class Nic
        {
            public NetworkInterface Iface;
            public long Rx, Tx;
            public bool Primed;
        }

        private static readonly string[] BadWords =
        {
            "virtual", "vethernet", "hyper-v", "vmware", "virtualbox", "loopback", "isatap", "teredo", "pseudo",
            "bluetooth", "npcap", "wfp", "tap-", "wireguard", "tunnel", "miniport", "vpn", "wan "
        };

        private readonly Dictionary<string, Nic> _nics = new Dictionary<string, Nic>();
        private readonly Stopwatch _clock = Stopwatch.StartNew();
        private long _lastTicks;
        private long _nextRefresh;

        public double DownBps, UpBps, Pct;

        private static bool Eligible(NetworkInterface n)
        {
            if (n.OperationalStatus != OperationalStatus.Up) return false;
            switch (n.NetworkInterfaceType)
            {
                case NetworkInterfaceType.Ethernet:
                case NetworkInterfaceType.GigabitEthernet:
                case NetworkInterfaceType.FastEthernetT:
                case NetworkInterfaceType.FastEthernetFx:
                case NetworkInterfaceType.Ethernet3Megabit:
                case NetworkInterfaceType.Wireless80211:
                case NetworkInterfaceType.Wwanpp:
                case NetworkInterfaceType.Wwanpp2:
                    break;
                default:
                    return false;
            }
            if (n.Speed <= 0) return false;
            string d = (n.Description ?? "").ToLowerInvariant() + " " + (n.Name ?? "").ToLowerInvariant();
            foreach (var w in BadWords) if (d.Contains(w)) return false;
            return true;
        }

        private void RefreshList()
        {
            var live = new HashSet<string>();
            NetworkInterface[] all;
            try { all = NetworkInterface.GetAllNetworkInterfaces(); } catch { return; }
            foreach (var n in all)
            {
                if (!Eligible(n)) continue;
                live.Add(n.Id);
                Nic nic;
                if (!_nics.TryGetValue(n.Id, out nic)) _nics[n.Id] = nic = new Nic();
                nic.Iface = n;
            }
            var gone = new List<string>();
            foreach (var id in _nics.Keys) if (!live.Contains(id)) gone.Add(id);
            foreach (var id in gone) _nics.Remove(id);
        }

        public void Read()
        {
            long now = _clock.ElapsedTicks;
            if (now >= _nextRefresh) { RefreshList(); _nextRefresh = now + 5 * Stopwatch.Frequency; }

            double dt = (now - _lastTicks) / (double)Stopwatch.Frequency;
            double down = 0, up = 0, pct = 0;
            foreach (var nic in _nics.Values)
            {
                IPv4InterfaceStatistics s;
                try { s = nic.Iface.GetIPv4Statistics(); } catch { continue; }
                long rx = s.BytesReceived, tx = s.BytesSent;
                if (nic.Primed && dt > 0.05)
                {
                    double dRx = Math.Max(0, rx - nic.Rx) / dt, dTx = Math.Max(0, tx - nic.Tx) / dt;
                    down += dRx; up += dTx;
                    double speed = nic.Iface.Speed;
                    if (speed > 0) pct = Math.Max(pct, Math.Max(dRx, dTx) * 8.0 / speed * 100.0);
                }
                nic.Rx = rx; nic.Tx = tx; nic.Primed = true;
            }
            _lastTicks = now;
            DownBps = down; UpBps = up; Pct = Math.Max(0, Math.Min(100, pct));
        }
    }
}
