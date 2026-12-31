use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
};

use jiff::tz::TimeZone;
use serde_json::Value;
use vde_words::Language;

use crate::catalogue::{CONTEXT, messages};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct City {
    pub zone: String,
    pub name: String,
    pub country: String,
    pub time_zone: TimeZone,
    sought: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cities {
    all: Vec<City>,
}

#[derive(Clone, Debug, Default)]
pub struct Tables {
    pub zones: String,
    pub countries: String,
    pub iso_codes: String,
    pub of_countries: Vec<u8>,
    pub of_cities: Vec<u8>,
}

impl City {
    pub fn is_about(&self, sought: &str) -> bool {
        sought
            .split_whitespace()
            .all(|word| self.sought.contains(&word.to_lowercase()))
    }
}

impl Cities {
    pub fn read(zones: &[String]) -> Self {
        Self::of(zones, &Tables::here(vde_words::spoken()))
    }

    pub fn of(zones: &[String], tables: &Tables) -> Self {
        let countries = tables.countries_by_code();
        let country_of: HashMap<&str, &str> = columns(&tables.zones)
            .filter_map(|line| Some((*line.get(2)?, *line.first()?)))
            .collect();
        let cities = named_cities(&tables.of_cities);
        let zones: Vec<&str> = if zones.is_empty() {
            country_of.keys().copied().collect()
        } else {
            zones.iter().map(String::as_str).collect()
        };

        let mut all: Vec<City> = zones
            .into_iter()
            .map(|zone| {
                let english = city_of(zone);
                let name = cities
                    .get(english.as_str())
                    .map_or_else(|| english.clone(), |name| (*name).to_owned());
                let country = country_of
                    .get(zone)
                    .and_then(|code| countries.get(*code))
                    .cloned()
                    .unwrap_or_default();
                let sought =
                    format!("{name} {english} {country} {}", zone.replace('_', " ")).to_lowercase();

                City {
                    zone: zone.to_owned(),
                    name,
                    country,
                    time_zone: TimeZone::get(zone).unwrap_or(TimeZone::UTC),
                    sought,
                }
            })
            .collect();

        all.sort_by_cached_key(|city| (city.name.to_lowercase(), city.zone.clone()));

        Self { all }
    }

    pub fn found<'a>(&'a self, sought: &'a str) -> impl Iterator<Item = &'a City> {
        self.all.iter().filter(move |city| city.is_about(sought))
    }

    pub fn of_the_zone(&self, zone: &str) -> Option<&City> {
        self.all.iter().find(|city| city.zone == zone)
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
}

impl Tables {
    pub fn here(language: Language) -> Self {
        const ZONES: &str = "/usr/share/zoneinfo";
        const ISO_CODES: &str = "/usr/share/iso-codes/json/iso_3166-1.json";
        const SPOKEN: &str = "/usr/share/locale";

        let of_the_zones =
            |name| fs::read_to_string(Path::new(ZONES).join(name)).unwrap_or_default();
        let catalogue = |names: &[&str]| {
            let folder = Path::new(SPOKEN).join(language.code()).join("LC_MESSAGES");

            names
                .iter()
                .find_map(|name| fs::read(folder.join(name)).ok())
                .unwrap_or_default()
        };
        let is_english = language == Language::English;

        Self {
            zones: of_the_zones("zone.tab"),
            countries: of_the_zones("iso3166.tab"),
            iso_codes: if is_english {
                String::new()
            } else {
                fs::read_to_string(ISO_CODES).unwrap_or_default()
            },
            of_countries: catalogue(&["iso_3166-1.mo", "iso_3166.mo"]),
            of_cities: catalogue(&["libgweather-4-locations.mo", "libgweather-locations.mo"]),
        }
    }

    pub fn countries_by_code(&self) -> BTreeMap<String, String> {
        let translated = messages(&self.of_countries);
        let listed: Value = serde_json::from_str(&self.iso_codes).unwrap_or_default();
        let known = listed["3166-1"].as_array().map_or(&[][..], Vec::as_slice);
        let mut all: BTreeMap<String, String> = columns(&self.countries)
            .filter_map(|line| {
                let (code, name) = (*line.first()?, *line.get(1)?);
                let name = translated.get(name).copied().unwrap_or(name);

                Some((code.to_owned(), name.to_owned()))
            })
            .collect();

        for country in known {
            let name = ["common_name", "name"]
                .into_iter()
                .filter_map(|key| country[key].as_str())
                .find_map(|english| translated.get(english));

            if let (Some(code), Some(name)) = (country["alpha_2"].as_str(), name) {
                all.insert(code.to_owned(), (*name).to_owned());
            }
        }

        all
    }
}

pub fn city_of(zone: &str) -> String {
    zone.rsplit('/').next().unwrap_or(zone).replace('_', " ")
}

fn columns(table: &str) -> impl Iterator<Item = Vec<&str>> {
    table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split('\t').collect())
}

fn named_cities(catalogue: &[u8]) -> HashMap<&str, &str> {
    const OF_A_CITY: &str = "City in ";

    messages(catalogue)
        .into_iter()
        .filter_map(|(from, to)| {
            let (context, name) = from.split_once(CONTEXT)?;

            (context.starts_with(OF_A_CITY) && !to.is_empty()).then_some((name, to))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Cities, Tables, city_of};
    use crate::catalogue::tests::compiled;

    fn german() -> Tables {
        Tables {
            zones: "# zones\nPL\t+5215+02100\tEurope/Warsaw\nGB\t+513030-0000731\tEurope/London\n\
                    AR\t-3124-06411\tAmerica/Argentina/Buenos_Aires\n"
                .to_owned(),
            countries: "PL\tPoland\nGB\tBritain (UK)\nAR\tArgentina\n".to_owned(),
            iso_codes: r#"{"3166-1":[{"alpha_2":"GB","name":"United Kingdom"}]}"#.to_owned(),
            of_countries: compiled(&[
                ("Poland", "Polen"),
                ("United Kingdom", "Vereinigtes Königreich"),
            ]),
            of_cities: compiled(&[
                ("City in Poland\u{4}Warsaw", "Warschau"),
                ("State in the US\u{4}London", "Nicht diese"),
            ]),
        }
    }

    fn zones() -> Vec<String> {
        [
            "Europe/Warsaw",
            "Europe/London",
            "America/Argentina/Buenos_Aires",
            "UTC",
        ]
        .map(str::to_owned)
        .into()
    }

    #[test]
    fn a_city_and_its_country_are_named_as_the_system_names_them() {
        let cities = Cities::of(&zones(), &german());
        let listed: Vec<(&str, &str)> = cities
            .found("")
            .map(|city| (city.name.as_str(), city.country.as_str()))
            .collect();

        assert_eq!(
            listed,
            [
                ("Buenos Aires", "Argentina"),
                ("London", "Vereinigtes Königreich"),
                ("UTC", ""),
                ("Warschau", "Polen"),
            ]
        );
    }

    #[test]
    fn a_city_is_found_by_either_name_by_its_country_and_by_its_zone() {
        let cities = Cities::of(&zones(), &german());
        let found = |sought| -> Vec<String> {
            cities.found(sought).map(|city| city.zone.clone()).collect()
        };

        for sought in ["warsch", "Warsaw", "polen", "europe/war"] {
            assert_eq!(found(sought), ["Europe/Warsaw"], "{sought}");
        }

        assert_eq!(found("aires argentina"), ["America/Argentina/Buenos_Aires"]);
        assert!(found("cairo").is_empty());
    }

    #[test]
    fn without_a_list_from_the_service_the_zones_of_the_system_are_offered() {
        let cities = Cities::of(&[], &german());

        assert_eq!(cities.found("").count(), 3);
        assert_eq!(city_of("America/New_York"), "New York");
    }
}
