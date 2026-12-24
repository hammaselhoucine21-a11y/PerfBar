using System;
using System.IO;
using System.Media;

namespace PerfBar.Ui
{
    /// <summary>A soft three-note chime, made in memory (no sound file to ship).</summary>
    internal static class Chime
    {
        private static byte[] _wav;
        public static bool Muted;                 // set by the automated checks

        public static void Play()
        {
            if (Muted) return;
            try
            {
                if (_wav == null) _wav = Make();
                new SoundPlayer(new MemoryStream(_wav)).Play();
            }
            catch { }
        }

        private static byte[] Make()
        {
            const int rate = 22050;
            double[] notes = { 523.25, 659.25, 783.99 };
            int n = rate * 2;
            var ms = new MemoryStream();
            var w = new BinaryWriter(ms);
            w.Write(new[] { 'R', 'I', 'F', 'F' }); w.Write(36 + n * 2);
            w.Write(new[] { 'W', 'A', 'V', 'E', 'f', 'm', 't', ' ' }); w.Write(16); w.Write((short)1); w.Write((short)1);
            w.Write(rate); w.Write(rate * 2); w.Write((short)2); w.Write((short)16);
            w.Write(new[] { 'd', 'a', 't', 'a' }); w.Write(n * 2);
            for (int i = 0; i < n; i++)
            {
                double t = i / (double)rate, s = 0;
                for (int k = 0; k < notes.Length; k++)
                {
                    double u = t - k * 0.22;
                    if (u > 0) s += Math.Sin(2 * Math.PI * notes[k] * u) * Math.Exp(-u * 3.0) * Math.Min(1, u * 60);
                }
                w.Write((short)(s * 6000));
            }
            w.Flush();
            return ms.ToArray();
        }
    }
}
