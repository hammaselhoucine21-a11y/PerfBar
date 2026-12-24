using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.Json;
using System.Threading;

namespace PerfBar.Metrics
{
    /// <summary>
    /// All-time token total exactly like Claude Code's /status > Stats ("Total tokens").
    /// Claude Code adds up input + output + cache read + cache write over EVERY assistant line in its session logs
    /// (sub-agent lines included, no de-duplication); checked against ~/.claude/stats-cache.json for a whole day.
    ///   total = sum of modelUsage in stats-cache.json (days up to lastComputedDate)
    ///         + the same sum over the logs of the days after that date, read incrementally.
    /// Runs on its own background thread; Total can be read from anywhere.
    /// </summary>
    internal sealed class TokenSource : IDisposable
    {
        private sealed class FileState { public long Offset; public long Tokens; }

        private readonly string _claudeDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".claude");
        private readonly Dictionary<string, FileState> _files = new Dictionary<string, FileState>();
        private readonly Thread _thread;
        private readonly ManualResetEventSlim _stop = new ManualResetEventSlim();
        private long _total;
        private long _cacheTotal;
        private DateTime _cacheDay = DateTime.MinValue;
        private DateTime _cacheStamp = DateTime.MinValue;

        public long Total { get { return Interlocked.Read(ref _total); } }
        public bool HasData { get; private set; }

        public TokenSource()
        {
            _thread = new Thread(Loop) { IsBackground = true, Name = "PerfBar.Tokens", Priority = ThreadPriority.BelowNormal };
            _thread.Start();
        }

        private void Loop()
        {
            while (!_stop.IsSet)
            {
                try { Refresh(); } catch { }
                _stop.Wait(15000);
            }
        }

        private void Refresh()
        {
            ReadCache();
            if (_cacheDay == DateTime.MinValue) return;       // no stats cache yet

            long live = 0;
            string projects = Path.Combine(_claudeDir, "projects");
            if (Directory.Exists(projects))
            {
                foreach (string path in Directory.EnumerateFiles(projects, "*.jsonl", SearchOption.AllDirectories))
                {
                    DateTime mt;
                    try { mt = File.GetLastWriteTime(path); } catch { continue; }
                    if (mt.Date <= _cacheDay) continue;       // nothing newer than the cache in this file

                    FileState st;
                    if (!_files.TryGetValue(path, out st)) _files[path] = st = new FileState();
                    try { Scan(path, st); } catch { }
                    live += st.Tokens;
                }
            }
            Interlocked.Exchange(ref _total, _cacheTotal + live);
            HasData = true;
        }

        private void ReadCache()
        {
            string p = Path.Combine(_claudeDir, "stats-cache.json");
            if (!File.Exists(p)) return;
            DateTime stamp = File.GetLastWriteTimeUtc(p);
            if (stamp == _cacheStamp) return;

            using (var fs = new FileStream(p, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            using (var doc = JsonDocument.Parse(fs))
            {
                var root = doc.RootElement;
                DateTime day;
                if (!root.TryGetProperty("lastComputedDate", out var d) ||
                    !DateTime.TryParseExact(d.GetString(), "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out day))
                    return;

                long sum = 0;
                if (root.TryGetProperty("modelUsage", out var mu))
                    foreach (var model in mu.EnumerateObject())
                        sum += Num(model.Value, "inputTokens") + Num(model.Value, "outputTokens") +
                               Num(model.Value, "cacheReadInputTokens") + Num(model.Value, "cacheCreationInputTokens");

                if (day != _cacheDay) _files.Clear();         // cache moved on: rescan the newer logs from scratch
                _cacheDay = day; _cacheTotal = sum; _cacheStamp = stamp;
            }
        }

        private static long Num(JsonElement e, string name)
        {
            JsonElement v;
            return e.TryGetProperty(name, out v) && v.ValueKind == JsonValueKind.Number ? v.GetInt64() : 0;
        }

        private static readonly byte[] UsageKey = Encoding.ASCII.GetBytes("\"usage\"");
        private byte[] _chunk = new byte[1 << 20];     // 1 MB read buffer, reused
        private byte[] _line = new byte[1 << 16];      // current line, grows when a line is long

        /// <summary>
        /// Reads only the bytes appended since last time, in 1 MB chunks, line by line (a session log can be hundreds of MB,
        /// so it is never loaded whole). The offset only moves past complete lines.
        /// </summary>
        private void Scan(string path, FileState st)
        {
            using (var fs = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete, 4096, FileOptions.SequentialScan))
            {
                if (fs.Length < st.Offset) { st.Offset = 0; st.Tokens = 0; }    // file was rewritten
                if (fs.Length == st.Offset) return;
                fs.Seek(st.Offset, SeekOrigin.Begin);

                int len = 0, n;
                while ((n = fs.Read(_chunk, 0, _chunk.Length)) > 0)
                {
                    int start = 0;
                    for (int i = 0; i < n; i++)
                    {
                        if (_chunk[i] != 10) continue;
                        Append(_chunk, start, i - start, ref len);
                        st.Offset += len + 1;
                        if (len >= 20 && new ReadOnlySpan<byte>(_line, 0, len).IndexOf(UsageKey) >= 0)
                        {
                            try { st.Tokens += LineTokens(new ReadOnlyMemory<byte>(_line, 0, len)); } catch { }
                        }
                        len = 0; start = i + 1;
                    }
                    Append(_chunk, start, n - start, ref len);              // incomplete last line: wait for the rest
                }
                if (_line.Length > (1 << 22)) _line = new byte[1 << 16];    // do not keep a huge buffer after a giant line
            }
        }

        private void Append(byte[] src, int start, int count, ref int len)
        {
            if (count <= 0) return;
            if (len + count > _line.Length) Array.Resize(ref _line, Math.Max(_line.Length * 2, len + count));
            Buffer.BlockCopy(src, start, _line, len, count);
            len += count;
        }

        private long LineTokens(ReadOnlyMemory<byte> line)
        {
            using (var doc = JsonDocument.Parse(line))
            {
                var o = doc.RootElement;
                JsonElement t;
                if (!o.TryGetProperty("type", out t) || t.GetString() != "assistant") return 0;
                if (!o.TryGetProperty("message", out var msg) || !msg.TryGetProperty("usage", out var u)) return 0;
                if (!o.TryGetProperty("timestamp", out var ts)) return 0;
                DateTimeOffset when;
                if (!DateTimeOffset.TryParse(ts.GetString(), CultureInfo.InvariantCulture, DateTimeStyles.None, out when)) return 0;
                if (when.ToLocalTime().Date <= _cacheDay) return 0;             // already inside the cache total
                return Num(u, "input_tokens") + Num(u, "output_tokens") +
                       Num(u, "cache_read_input_tokens") + Num(u, "cache_creation_input_tokens");
            }
        }

        public static string Format(long tokens)
        {
            var ci = CultureInfo.InvariantCulture;
            if (tokens >= 1000000000L) return (tokens / 1e9).ToString("F1", ci) + "B";
            if (tokens >= 1000000L) return (tokens / 1e6).ToString("F1", ci) + "M";
            if (tokens >= 1000L) return (tokens / 1e3).ToString("F1", ci) + "K";
            return tokens.ToString(ci);
        }

        public void Dispose() { _stop.Set(); }
    }
}
