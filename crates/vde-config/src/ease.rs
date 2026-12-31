use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Colours {
    #[default]
    AsTheyAre,
    Grey,
    ForWeakRed,
    ForWeakGreen,
    ForWeakBlue,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Ease {
    #[serde(rename = "high-contrast")]
    pub is_in_high_contrast: bool,
    pub colours: Colours,
    #[serde(rename = "keys-stick")]
    pub do_keys_stick: bool,
    #[serde(rename = "keys-held-for")]
    pub are_keys_held_for: u32,
    #[serde(rename = "keys-rest-for")]
    pub do_keys_rest_for: u32,
}

impl Ease {
    pub const LONGEST: u32 = 1000;

    pub fn held_for(&self) -> Duration {
        Duration::from_millis(self.are_keys_held_for.min(Self::LONGEST).into())
    }

    pub fn rests_for(&self) -> Duration {
        Duration::from_millis(self.do_keys_rest_for.min(Self::LONGEST).into())
    }
}
