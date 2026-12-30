use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use vde_core::Edge;
use vde_theme::Appearance;

use crate::error::{Error, Result};

pub const VERSION: u32 = 1;

const FILE: &str = "vde/settings.toml";

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Keyboard {
    pub layout: Option<String>,
    pub variant: String,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Screen {
    pub scale: Option<f64>,
}

#[derive(Deserialize)]
#[serde(remote = "Edge", rename_all = "kebab-case")]
enum EdgeName {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Panel {
    #[serde(with = "EdgeName")]
    pub edge: Edge,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Wallpaper {
    pub picture: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Settings {
    pub version: u32,
    pub appearance: Appearance,
    pub keyboard: Keyboard,
    pub screens: BTreeMap<String, Screen>,
    pub panel: Panel,
    pub wallpaper: Wallpaper,
}

impl Default for Panel {
    fn default() -> Self {
        Self { edge: Edge::Bottom }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            appearance: Appearance::default(),
            keyboard: Keyboard::default(),
            screens: BTreeMap::new(),
            panel: Panel::default(),
            wallpaper: Wallpaper::default(),
        }
    }
}

impl Settings {
    pub fn load() -> Result<Self> {
        Self::read(&place()?)
    }

    pub fn read(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parsed(path, &text),
            Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(Error::Read {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    fn parsed(path: &Path, text: &str) -> Result<Self> {
        let settings: Self = toml::from_str(text).map_err(|source| Error::Parse {
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;

        if settings.version > VERSION {
            return Err(Error::TooNew {
                path: path.to_path_buf(),
                found: settings.version,
                known: VERSION,
            });
        }

        Ok(settings)
    }
}

pub(crate) fn place() -> Result<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };

    absolute("XDG_CONFIG_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".config")))
        .map(|folder| folder.join(FILE))
        .ok_or(Error::NoHome)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use vde_core::Edge;
    use vde_theme::Appearance;

    use super::{Settings, VERSION};
    use crate::Error;

    fn parsed(text: &str) -> crate::Result<Settings> {
        Settings::parsed(Path::new("settings.toml"), text)
    }

    #[test]
    fn what_a_file_leaves_out_keeps_its_default() {
        assert_eq!(parsed("").unwrap(), Settings::default());
        assert_eq!(
            parsed("appearance = \"light\"").unwrap(),
            Settings {
                appearance: Appearance::Light,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn a_keyboard_has_the_layout_it_is_given() {
        let settings =
            parsed("[keyboard]\nlayout = \"us,it\"\noptions = [\"ctrl:nocaps\"]").unwrap();

        assert_eq!(settings.keyboard.layout.as_deref(), Some("us,it"));
        assert_eq!(settings.keyboard.variant, "");
        assert_eq!(settings.keyboard.options, ["ctrl:nocaps"]);
    }

    #[test]
    fn a_screen_has_the_scale_it_is_given_by_name() {
        let settings = parsed("[screens.DP-1]\nscale = 1.5\n[screens.eDP-1]\nscale = 2").unwrap();

        assert_eq!(settings.screens["DP-1"].scale, Some(1.5));
        assert_eq!(settings.screens["eDP-1"].scale, Some(2.0));
    }

    #[test]
    fn a_panel_lies_along_the_edge_it_is_given() {
        let settings = parsed("[panel]\nedge = \"left\"").unwrap();

        assert_eq!(settings.panel.edge, Edge::Left);
        assert!(parsed("[panel]\nedge = \"middle\"").is_err());
    }

    #[test]
    fn a_file_that_is_missing_reads_as_the_defaults() {
        let settings = Settings::read(Path::new("/nonexistent/settings.toml")).unwrap();

        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn a_file_of_a_later_version_is_refused() {
        let refused = parsed(&format!("version = {}", VERSION + 1));

        assert!(matches!(refused, Err(Error::TooNew { found, .. }) if found == VERSION + 1));
    }
}
