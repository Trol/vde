use serde::{Deserialize, Serialize};

use crate::settings::is_between;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum When {
    Always,
    Sunset,
    #[default]
    Hours,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct NightLight {
    #[serde(rename = "on")]
    pub is_on: bool,
    pub when: When,
    pub from: u32,
    pub to: u32,
    pub warmth: u32,
}

impl Default for NightLight {
    fn default() -> Self {
        Self {
            is_on: false,
            when: When::default(),
            from: 20,
            to: 7,
            warmth: 3400,
        }
    }
}

impl NightLight {
    pub const WARMEST: u32 = 2000;
    pub const COOLEST: u32 = 6500;

    pub fn kelvin(&self) -> u32 {
        self.warmth.clamp(Self::WARMEST, Self::COOLEST)
    }

    pub const fn is_in_its_hours(&self, hour: u32) -> bool {
        is_between(self.from, self.to, hour)
    }
}

#[cfg(test)]
mod tests {
    use super::NightLight;

    #[test]
    fn the_hours_of_a_night_go_over_midnight_and_within_one_day_too() {
        let night = NightLight::default();
        let noon = NightLight {
            from: 12,
            to: 14,
            ..night
        };

        for (hour, over_midnight, within_the_day) in [
            (19, false, false),
            (20, true, false),
            (0, true, false),
            (6, true, false),
            (7, false, false),
            (12, false, true),
            (14, false, false),
        ] {
            assert_eq!(night.is_in_its_hours(hour), over_midnight, "{hour}");
            assert_eq!(noon.is_in_its_hours(hour), within_the_day, "{hour}");
        }
    }

    #[test]
    fn warmth_past_its_bounds_is_held_at_them() {
        let of = |warmth| {
            NightLight {
                warmth,
                ..NightLight::default()
            }
            .kelvin()
        };

        assert_eq!(of(3400), 3400);
        assert_eq!(of(0), NightLight::WARMEST);
        assert_eq!(of(u32::MAX), NightLight::COOLEST);
    }
}
