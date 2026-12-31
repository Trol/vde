use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Resampling {
    Light,
    Fine,
    Best,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Depth {
    #[serde(rename = "16-bit")]
    Sixteen,
    #[serde(rename = "24-bit")]
    TwentyFour,
    #[serde(rename = "32-bit")]
    ThirtyTwo,
    #[serde(rename = "32-bit-float")]
    Float,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct DeviceSound {
    pub bits: Option<Depth>,
    pub rate: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ProgramSound {
    pub heard_as: Vec<String>,
    pub rate: Option<u32>,
    pub resampling: Option<Resampling>,
    pub buffer: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Sound {
    pub rates: Vec<u32>,
    pub resampling: Option<Resampling>,
    pub buffer: Option<u32>,
    pub devices: BTreeMap<String, DeviceSound>,
    pub programs: BTreeMap<String, ProgramSound>,
}

impl Sound {
    pub const RATES: [u32; 10] = [
        44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 705_600, 768_000,
    ];
    pub const BUFFERS: [u32; 6] = [64, 128, 256, 512, 1024, 2048];
}
