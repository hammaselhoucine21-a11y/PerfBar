using System;
using System.Collections.Generic;
using System.Globalization;

namespace PerfBar.Metrics
{
    internal enum PrayerKind { Normal, Soon, Now }

    /// <summary>What the pill shows: the next prayer (or the one that just started).</summary>
    internal sealed class PrayerInfo
    {
        public string Name;          // "Asr"
        public string NameAr;        // Arabic name
        public DateTime Local;       // prayer time on the Moroccan clock
        public TimeSpan Remaining;   // until the prayer (Normal / Soon)
        public TimeSpan Since;       // since the prayer started (Now)
        public PrayerKind Kind;
        public string Key;           // "2026-12-07-Asr": one glow per prayer
        public string DayLine;       // "Fajr 06:28 · Dhuhr 13:05 · ..." (today)
    }

    /// <summary>
    /// Prayer times for a Moroccan city, worked out offline (no internet). Morocco method: Fajr 19 degrees, Isha 17 degrees,
    /// Asr with the standard shadow, Dhuhr and Maghrib 5 minutes after the sun's passage / sunset (like the Habous timetable).
    /// Times are shown on the Moroccan clock, taken from Windows' "Morocco Standard Time" zone data (so Morocco's own clock
    /// rules, including Ramadan, apply whatever the PC's own time zone is set to). The countdown always uses real (UTC) instants.
    /// </summary>
    internal static class PrayerCalc
    {
        private static double Lat = 34.6814, Lon = -1.9086;      // the chosen city (default Oujda)
        public static string City = "Oujda";
        public static void SetCity(string name)
        {
            var c = Cities.Find(name) ?? Cities.All[0];
            City = c.Name; Lat = c.Lat; Lon = c.Lon;
        }
        private static readonly string[] Names = { "Fajr", "Dhuhr", "Asr", "Maghrib", "Isha" };
        private static readonly string[] NamesAr =
        {
            "الفجر",                               // الفجر
            "الظهر",                               // الظهر
            "العصر",                               // العصر
            "المغرب",                         // المغرب
            "العشاء"                          // العشاء
        };
        public const int SoonMinutes = 10;      // amber when this close
        public const int NowMinutes = 5;        // "NOW" for this long after the time

        public static string[] PrayerNames { get { return Names; } }

        private static TimeZoneInfo _tz;
        private static bool _tzTried;

        /// <summary>Moroccan clock offset at a real (UTC) instant. Falls back to UTC+0 if Windows has no Morocco zone.</summary>
        public static TimeSpan Offset(DateTime utc)
        {
            if (!_tzTried)
            {
                _tzTried = true;
                try { _tz = TimeZoneInfo.FindSystemTimeZoneById("Morocco Standard Time"); } catch { _tz = null; }
            }
            try { if (_tz != null) return _tz.GetUtcOffset(DateTime.SpecifyKind(utc, DateTimeKind.Utc)); } catch { }
            return TimeSpan.Zero;
        }

        /// <summary>The five prayers of one Moroccan calendar date as UTC instants.</summary>
        public static DateTime[] Day(DateTime date, int[] adjust)
        {
            double doy = date.DayOfYear;
            double g = 2 * Math.PI / 365.0 * (doy - 1);                  // fractional year at 12:00 UTC
            double eq = 229.18 * (0.000075 + 0.001868 * Math.Cos(g) - 0.032077 * Math.Sin(g)
                                  - 0.014615 * Math.Cos(2 * g) - 0.040849 * Math.Sin(2 * g));   // equation of time, minutes
            double decl = 0.006918 - 0.399912 * Math.Cos(g) + 0.070257 * Math.Sin(g) - 0.006758 * Math.Cos(2 * g)
                          + 0.000907 * Math.Sin(2 * g) - 0.002697 * Math.Cos(3 * g) + 0.00148 * Math.Sin(3 * g);
            double latR = Lat * Math.PI / 180;
            double noon = 720 - 4 * Lon - eq;                            // solar noon, minutes after 00:00 UTC

            Func<double, double> ha = delegate (double altDeg)           // hour angle in minutes
            {
                double a = altDeg * Math.PI / 180;
                double c = (Math.Sin(a) - Math.Sin(latR) * Math.Sin(decl)) / (Math.Cos(latR) * Math.Cos(decl));
                return 4 * (Math.Acos(Math.Max(-1.0, Math.Min(1.0, c))) * 180 / Math.PI);
            };
            double asrAlt = Math.Atan(1.0 / (1.0 + Math.Tan(Math.Abs(latR - decl)))) * 180 / Math.PI;

            double[] min =
            {
                noon - ha(-19),            // Fajr
                noon + 5,                  // Dhuhr
                noon + ha(asrAlt),         // Asr
                noon + ha(-0.833) + 5,     // Maghrib
                noon + ha(-17)             // Isha
            };
            var utc0 = new DateTime(date.Year, date.Month, date.Day, 0, 0, 0, DateTimeKind.Utc);
            var res = new DateTime[5];
            for (int i = 0; i < 5; i++)
            {
                int adj = adjust != null && adjust.Length == 5 ? adjust[i] : 0;
                res[i] = utc0.AddMinutes(Math.Round(min[i]) + adj);
            }
            return res;
        }

        private sealed class Ev { public DateTime Utc; public int Idx; public DateTime Date; public TimeSpan Off; }

        public static PrayerInfo State(DateTime utcNow, int[] adjust)
        {
            // the five prayers of one civil day all fall inside the same UTC date in Morocco, so work per UTC date
            DateTime date = utcNow.Date;
            var evs = new List<Ev>();
            for (int d = -1; d <= 1; d++)
            {
                DateTime[] t = Day(date.AddDays(d), adjust);
                for (int i = 0; i < 5; i++)
                {
                    TimeSpan off = Offset(t[i]);
                    evs.Add(new Ev { Utc = t[i], Idx = i, Date = (t[i] + off).Date, Off = off });
                }
            }
            evs.Sort(delegate (Ev a, Ev b) { return a.Utc.CompareTo(b.Utc); });

            Ev last = null, next = null;
            foreach (var e in evs) { if (e.Utc <= utcNow) last = e; else { next = e; break; } }
            if (next == null) return null;

            var info = new PrayerInfo();
            Ev pick = next;
            if (last != null && utcNow - last.Utc < TimeSpan.FromMinutes(NowMinutes))
            {
                pick = last; info.Kind = PrayerKind.Now; info.Since = utcNow - last.Utc;
            }
            else
            {
                info.Remaining = next.Utc - utcNow;
                info.Kind = info.Remaining <= TimeSpan.FromMinutes(SoonMinutes) ? PrayerKind.Soon : PrayerKind.Normal;
            }
            info.Name = Names[pick.Idx];
            info.NameAr = NamesAr[pick.Idx];
            info.Local = pick.Utc + pick.Off;
            info.Key = pick.Date.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture) + "-" + info.Name;

            // today's five times on the Moroccan clock
            DateTime[] today = Day(date, adjust);
            var parts = new string[5];
            for (int i = 0; i < 5; i++) parts[i] = Names[i] + " " + (today[i] + Offset(today[i])).ToString("HH:mm", CultureInfo.InvariantCulture);
            info.DayLine = string.Join(" · ", parts);
            return info;
        }

        /// <summary>The next sunrise or sunset on the Moroccan clock, e.g. "Sunset 18:20".</summary>
        public static string NextSun(DateTime utcNow)
        {
            for (int d = 0; d <= 1; d++)
            {
                DateTime date = utcNow.Date.AddDays(d);
                double[] sun = Sun(date);
                var names = new[] { "Sunrise ", "Sunset " };
                for (int i = 0; i < 2; i++)
                {
                    var t = new DateTime(date.Year, date.Month, date.Day, 0, 0, 0, DateTimeKind.Utc).AddMinutes(Math.Round(sun[i]));
                    if (t > utcNow) return names[i] + (t + Offset(t)).ToString("HH:mm", CultureInfo.InvariantCulture);
                }
            }
            return "–";
        }

        private static double[] Sun(DateTime date)
        {
            double g = 2 * Math.PI / 365.0 * (date.DayOfYear - 1);
            double eq = 229.18 * (0.000075 + 0.001868 * Math.Cos(g) - 0.032077 * Math.Sin(g) - 0.014615 * Math.Cos(2 * g) - 0.040849 * Math.Sin(2 * g));
            double decl = 0.006918 - 0.399912 * Math.Cos(g) + 0.070257 * Math.Sin(g) - 0.006758 * Math.Cos(2 * g)
                          + 0.000907 * Math.Sin(2 * g) - 0.002697 * Math.Cos(3 * g) + 0.00148 * Math.Sin(3 * g);
            double latR = Lat * Math.PI / 180;
            double c = (Math.Sin(-0.833 * Math.PI / 180) - Math.Sin(latR) * Math.Sin(decl)) / (Math.Cos(latR) * Math.Cos(decl));
            double h = 4 * (Math.Acos(Math.Max(-1.0, Math.Min(1.0, c))) * 180 / Math.PI);
            double noon = 720 - 4 * Lon - eq;
            return new[] { noon - h, noon + h };
        }

        /// <summary>"2h 05m", "34m"; rounds up so the last minute shows "1m".</summary>
        public static string FormatRemaining(TimeSpan t)
        {
            int m = (int)Math.Ceiling(Math.Max(0, t.TotalSeconds) / 60.0);
            if (m >= 60) return (m / 60).ToString(CultureInfo.InvariantCulture) + "h " + (m % 60).ToString("00", CultureInfo.InvariantCulture) + "m";
            return m.ToString(CultureInfo.InvariantCulture) + "m";
        }
    }
}
