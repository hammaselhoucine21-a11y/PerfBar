//! Every kind of thing that can be put on the bar.

/// What option the gear offers for an item.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Opt {
    None,
    Seconds,
    Countdown,
    Text,
    Url,
}

pub struct ItemDef {
    pub kind: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub label: &'static str,
    pub color: &'static str,
    /// drawn by the bar itself (in the default set)
    pub core: bool,
    /// may be added more than once
    pub multi: bool,
    /// needs the internet
    pub online: bool,
    pub opt: Opt,
}

const fn d(kind: &'static str, group: &'static str, name: &'static str, desc: &'static str, label: &'static str, color: &'static str) -> ItemDef {
    ItemDef { kind, group, name, desc, label, color, core: false, multi: false, online: false, opt: Opt::None }
}

impl ItemDef {
    const fn core(mut self) -> Self {
        self.core = true;
        self
    }
    const fn multi(mut self) -> Self {
        self.multi = true;
        self
    }
    const fn web(mut self) -> Self {
        self.online = true;
        self
    }
    const fn opt(mut self, o: Opt) -> Self {
        self.opt = o;
        self
    }
}

pub static ALL: [ItemDef; 36] = [
    d("cpu", "PC", "CPU", "Processor load", "CPU", "#4dabf7").core(),
    d("ram", "PC", "RAM", "Memory used", "RAM", "#b197fc").core(),
    d("gpu1", "PC", "GPU 1", "Graphics card load", "GPU 1", "#69db7c").core(),
    d("gpu2", "PC", "GPU 2", "Second graphics card", "GPU 2", "#38d9a9").core(),
    d("net", "PC", "Network", "Percent and speeds", "NET", "#ffd43b").core(),
    d("disks", "PC", "Disks", "Activity per drive", "", "#ff8787").core(),
    d("trades", "Nexa", "Trades", "Nexa total and tests", "Trades", "#868e96").core(),
    d("prayer", "Faith", "Next prayer", "Time and time left", "", "#3ddc97").core(),
    d("tokens", "AI", "Tokens", "Claude, all time", "Tokens", "#a5d8ff").core(),
    d("clock", "Time", "Clock", "The time, with or without seconds", "", "#f1f3f5").opt(Opt::Seconds),
    d("date", "Time", "Date", "Day and date", "", "#ced4da"),
    d("hijri", "Faith", "Hijri date", "Today in the Islamic calendar", "", "#96f2d7"),
    d("ramadan", "Faith", "Days to Ramadan", "Countdown to the next Ramadan", "Ramadan", "#63e6be"),
    d("sunrise", "Faith", "Sunrise / sunset", "The next one, worked out offline", "", "#ffc078"),
    d("countdown", "Time", "Countdown", "Days and hours to your own date", "Countdown", "#f783ac").multi().opt(Opt::Countdown),
    d("uptime", "PC", "Uptime", "How long the PC has been on", "Up", "#da77f2"),
    d("cpuclock", "PC", "CPU speed", "Current clock in GHz", "Speed", "#74c0fc"),
    d("ramgb", "PC", "RAM in GB", "Used and total memory", "Mem", "#9775fa"),
    d("top", "PC", "Busiest app", "The program using the most CPU", "Top", "#ffa8a8"),
    d("procs", "PC", "Processes", "How many are running", "Procs", "#adb5bd"),
    d("gputemp", "PC", "GPU temp", "Degrees for each card", "Temp", "#ff922b"),
    d("gpumem", "PC", "GPU memory", "Video memory in use", "VRAM", "#20c997"),
    d("gpupower", "PC", "GPU power", "Watts drawn by the cards", "Power", "#fab005"),
    d("gpufan", "PC", "GPU fan", "Fan speed", "Fan", "#99e9f2"),
    d("diskfree", "PC", "Free space", "Room left on each drive", "Free", "#e599f7"),
    d("battery", "PC", "Battery / UPS", "Only if the PC reports one", "Battery", "#94d82d"),
    d("ping", "Network", "Ping", "Delay to 1.1.1.1", "Ping", "#66d9e8").web(),
    d("ip", "Network", "Local IP", "This PC's address at home", "IP", "#748ffc"),
    d("datatoday", "Network", "Data since start", "Downloaded and uploaded", "Data", "#ffe066"),
    d("weather", "Online", "Weather", "Temperature in your city", "", "#74c0fc").web(),
    d("btc", "Online", "Bitcoin", "Price in dollars", "BTC", "#f7931a").web(),
    d("eth", "Online", "Ethereum", "Price in dollars", "ETH", "#8c8cff").web(),
    d("gold", "Online", "Gold", "Price of PAXG, one ounce", "Gold", "#ffd43b").web(),
    d("usdmad", "Online", "Dollar to dirham", "1 USD in MAD", "USD/MAD", "#51cf66").web(),
    d("text", "Yours", "Custom text", "Any short note or name", "", "#66d9e8").multi().opt(Opt::Text),
    d("custom", "Yours", "Custom number", "A value from your own local link", "Value", "#4dabf7").multi().opt(Opt::Url),
];

pub fn find(kind: &str) -> Option<&'static ItemDef> {
    ALL.iter().find(|d| d.kind == kind)
}
