use serde::{Deserialize, Serialize};

use crate::of_day::OfDay;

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
    pub from: OfDay,
    pub to: OfDay,
    pub warmth: u32,
}

impl Default for NightLight {
    fn default() -> Self {
        Self {
            is_on: false,
            when: When::default(),
            from: OfDay::at(20, 0),
            to: OfDay::at(7, 0),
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
}

#[cfg(test)]
mod tests {
    use super::NightLight;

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
