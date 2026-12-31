use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InACorner {
    #[default]
    Nothing,
    AllWindows,
    TheDesktop,
    StartMenu,
    Lock,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Corners {
    pub top_left: InACorner,
    pub top_right: InACorner,
    pub bottom_left: InACorner,
    pub bottom_right: InACorner,
}

impl Corners {
    pub const fn at(&self, is_right: bool, is_low: bool) -> InACorner {
        match (is_right, is_low) {
            (false, false) => self.top_left,
            (true, false) => self.top_right,
            (false, true) => self.bottom_left,
            (true, true) => self.bottom_right,
        }
    }
}
