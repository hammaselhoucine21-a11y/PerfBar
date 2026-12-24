//! Moroccan cities for prayer times and weather.

pub struct City {
    pub name: &'static str,
    pub lat: f64,
    pub lon: f64,
}

const fn c(name: &'static str, lat: f64, lon: f64) -> City {
    City { name, lat, lon }
}

pub static ALL: [City; 12] = [
    c("Oujda", 34.6814, -1.9086),
    c("Casablanca", 33.5731, -7.5898),
    c("Rabat", 34.0209, -6.8416),
    c("Fes", 34.0331, -5.0003),
    c("Marrakesh", 31.6295, -7.9811),
    c("Tangier", 35.7595, -5.8340),
    c("Agadir", 30.4278, -9.5981),
    c("Meknes", 33.8935, -5.5473),
    c("Nador", 35.1681, -2.9335),
    c("Tetouan", 35.5785, -5.3684),
    c("Laayoune", 27.1253, -13.1625),
    c("Dakhla", 23.6848, -15.9580),
];

pub fn find(name: &str) -> Option<&'static City> {
    ALL.iter().find(|c| c.name == name)
}

/// The chosen city, or Oujda.
pub fn get(name: &str) -> &'static City {
    find(name).unwrap_or(&ALL[0])
}
