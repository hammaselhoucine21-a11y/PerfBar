using System.Collections.Generic;
using System.Linq;

namespace PerfBar
{
    /// <summary>What option the gear popup offers for an item.</summary>
    internal enum ItemOption { None, Seconds, Countdown, Text, Url }

    /// <summary>One kind of thing that can be put on the bar.</summary>
    internal sealed class ItemDef
    {
        public string Type, Group, Name, Desc, Label, Color;
        public bool Core;            // drawn by the bar itself (in the default set)
        public bool Multi;           // may be added more than once
        public bool Online;          // needs the internet
        public ItemOption Option;
    }

    internal static class ItemCatalog
    {
        private static ItemDef D(string type, string group, string name, string desc, string label, string color,
            bool core = false, bool multi = false, bool online = false, ItemOption opt = ItemOption.None)
        {
            return new ItemDef { Type = type, Group = group, Name = name, Desc = desc, Label = label, Color = color, Core = core, Multi = multi, Online = online, Option = opt };
        }

        public static readonly ItemDef[] All =
        {
            D("cpu", "PC", "CPU", "Processor load", "CPU", "#4dabf7", core: true),
            D("ram", "PC", "RAM", "Memory used", "RAM", "#b197fc", core: true),
            D("gpu1", "PC", "GPU 1", "Graphics card load", "GPU 1", "#69db7c", core: true),
            D("gpu2", "PC", "GPU 2", "Second graphics card", "GPU 2", "#38d9a9", core: true),
            D("net", "PC", "Network", "Percent and speeds", "NET", "#ffd43b", core: true),
            D("disks", "PC", "Disks", "Activity per drive", "", "#ff8787", core: true),
            D("trades", "Nexa", "Trades", "Nexa total and tests", "Trades", "#868e96", core: true),
            D("prayer", "Faith", "Next prayer", "Time and time left", "", "#3ddc97", core: true),
            D("tokens", "AI", "Tokens", "Claude, all time", "Tokens", "#a5d8ff", core: true),

            D("clock", "Time", "Clock", "The time, with or without seconds", "", "#f1f3f5", opt: ItemOption.Seconds),
            D("date", "Time", "Date", "Day and date", "", "#ced4da"),
            D("hijri", "Faith", "Hijri date", "Today in the Islamic calendar", "", "#96f2d7"),
            D("ramadan", "Faith", "Days to Ramadan", "Countdown to the next Ramadan", "Ramadan", "#63e6be"),
            D("sunrise", "Faith", "Sunrise / sunset", "The next one, worked out offline", "", "#ffc078"),
            D("countdown", "Time", "Countdown", "Days and hours to your own date", "Countdown", "#f783ac", multi: true, opt: ItemOption.Countdown),
            D("uptime", "PC", "Uptime", "How long the PC has been on", "Up", "#da77f2"),

            D("cpuclock", "PC", "CPU speed", "Current clock in GHz", "Speed", "#74c0fc"),
            D("ramgb", "PC", "RAM in GB", "Used and total memory", "Mem", "#9775fa"),
            D("top", "PC", "Busiest app", "The program using the most CPU", "Top", "#ffa8a8"),
            D("procs", "PC", "Processes", "How many are running", "Procs", "#adb5bd"),
            D("gputemp", "PC", "GPU temp", "Degrees for each card", "Temp", "#ff922b"),
            D("gpumem", "PC", "GPU memory", "Video memory in use", "VRAM", "#20c997"),
            D("gpupower", "PC", "GPU power", "Watts drawn by the cards", "Power", "#fab005"),
            D("gpufan", "PC", "GPU fan", "Fan speed", "Fan", "#99e9f2"),
            D("diskfree", "PC", "Free space", "Room left on each drive", "Free", "#e599f7"),
            D("battery", "PC", "Battery / UPS", "Only if the PC reports one", "Battery", "#94d82d"),

            D("ping", "Network", "Ping", "Delay to 1.1.1.1", "Ping", "#66d9e8", online: true),
            D("ip", "Network", "Local IP", "This PC's address at home", "IP", "#748ffc"),
            D("datatoday", "Network", "Data since start", "Downloaded and uploaded", "Data", "#ffe066"),

            D("weather", "Online", "Weather", "Temperature in your city", "", "#74c0fc", online: true),
            D("btc", "Online", "Bitcoin", "Price in dollars", "BTC", "#f7931a", online: true),
            D("eth", "Online", "Ethereum", "Price in dollars", "ETH", "#8c8cff", online: true),
            D("gold", "Online", "Gold", "Price of PAXG, one ounce", "Gold", "#ffd43b", online: true),
            D("usdmad", "Online", "Dollar to dirham", "1 USD in MAD", "USD/MAD", "#51cf66", online: true),

            D("text", "Yours", "Custom text", "Any short note or name", "", "#66d9e8", multi: true, opt: ItemOption.Text),
            D("custom", "Yours", "Custom number", "A value from your own local link", "Value", "#4dabf7", multi: true, opt: ItemOption.Url),
        };

        private static readonly Dictionary<string, ItemDef> _byType = All.ToDictionary(d => d.Type);
        public static ItemDef Find(string type) { ItemDef d; return type != null && _byType.TryGetValue(type, out d) ? d : null; }
    }
}
