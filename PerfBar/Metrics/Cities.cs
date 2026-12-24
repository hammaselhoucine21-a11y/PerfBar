using System.Linq;

namespace PerfBar.Metrics
{
    internal sealed class City
    {
        public string Name;
        public double Lat, Lon;
    }

    /// <summary>Moroccan cities for prayer times and weather.</summary>
    internal static class Cities
    {
        private static City C(string n, double la, double lo) { return new City { Name = n, Lat = la, Lon = lo }; }

        public static readonly City[] All =
        {
            C("Oujda", 34.6814, -1.9086), C("Casablanca", 33.5731, -7.5898), C("Rabat", 34.0209, -6.8416),
            C("Fes", 34.0331, -5.0003), C("Marrakesh", 31.6295, -7.9811), C("Tangier", 35.7595, -5.8340),
            C("Agadir", 30.4278, -9.5981), C("Meknes", 33.8935, -5.5473), C("Nador", 35.1681, -2.9335),
            C("Tetouan", 35.5785, -5.3684), C("Laayoune", 27.1253, -13.1625), C("Dakhla", 23.6848, -15.9580),
        };

        public static City Find(string name) { return All.FirstOrDefault(c => c.Name == name); }
    }
}
