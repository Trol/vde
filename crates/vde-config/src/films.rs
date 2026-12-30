use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Films {
    #[serde(rename = "pointer")]
    pub shows_the_pointer: bool,
    #[serde(rename = "sound")]
    pub has_the_sound: bool,
    #[serde(rename = "microphone")]
    pub has_the_microphone: bool,
}

impl Default for Films {
    fn default() -> Self {
        Self {
            shows_the_pointer: true,
            has_the_sound: true,
            has_the_microphone: false,
        }
    }
}
