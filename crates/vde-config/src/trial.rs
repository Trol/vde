use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use crate::{
    error::{Error, Result},
    screens::Screen,
    settings::{Settings, VERSION, place},
    written::replaced,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trial {
    settings: PathBuf,
    before: PathBuf,
}

impl Trial {
    pub fn here() -> Result<Self> {
        Ok(Self::of(&place()?))
    }

    fn of(settings: &Path) -> Self {
        const BEFORE: &str = "screens-before.toml";

        Self {
            settings: settings.to_path_buf(),
            before: settings.with_file_name(BEFORE),
        }
    }

    pub fn is_on(&self) -> bool {
        self.before.exists()
    }

    pub fn begin(&self, before: &BTreeMap<String, Screen>) -> Result<()> {
        if self.is_on() {
            return Ok(());
        }

        replaced(&self.before, &format!("version = {VERSION}\n")).map_err(|source| {
            Error::Write {
                path: self.before.clone(),
                source,
            }
        })?;
        Settings {
            screens: before.clone(),
            ..Settings::default()
        }
        .write(&self.before)
    }

    pub fn keep(&self) -> Result<()> {
        match fs::remove_file(&self.before) {
            Err(source) if source.kind() != io::ErrorKind::NotFound => Err(Error::Write {
                path: self.before.clone(),
                source,
            }),

            _ => Ok(()),
        }
    }

    pub fn take_back(&self) -> Result<()> {
        if !self.is_on() {
            return Ok(());
        }

        let before = Settings::read(&self.before)?.screens;
        let mut settings = Settings::read(&self.settings)?;

        for (name, screen) in &mut settings.screens {
            if !before.contains_key(name) {
                *screen = Screen::default();
            }
        }

        settings.screens.extend(before);
        settings.write(&self.settings)?;
        self.keep()
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, env, fs, process};

    use super::Trial;
    use crate::{screens::Screen, settings::Settings};

    #[test]
    fn what_nobody_said_yes_to_is_as_it_was_before_the_first_change() {
        let folder = env::temp_dir().join(format!("vde-trial-{}", process::id()));
        let path = folder.join("settings.toml");
        let trial = Trial::of(&path);
        let scaled = |scale| Screen {
            scale: Some(scale),
            ..Screen::default()
        };
        let with = |screens: &[(&str, Screen)]| Settings {
            screens: screens
                .iter()
                .map(|(name, screen)| ((*name).to_owned(), screen.clone()))
                .collect(),
            ..Settings::default()
        };

        let before = with(&[("DP-1", scaled(1.5))]);

        before.write(&path).unwrap();
        trial.begin(&before.screens).unwrap();

        let off = Screen {
            is_on: false,
            ..scaled(1.5)
        };
        let after = with(&[("DP-1", off), ("DP-2", scaled(2.0))]);

        after.write(&path).unwrap();
        trial.begin(&after.screens).unwrap();
        trial.take_back().unwrap();

        let now = Settings::read(&path).unwrap().screens;

        assert!(!trial.is_on());
        assert_eq!(now.get("DP-1"), Some(&scaled(1.5)));
        assert_eq!(
            now.get("DP-2").cloned().unwrap_or_default(),
            Screen::default()
        );

        trial.begin(&BTreeMap::new()).unwrap();

        assert!(trial.is_on());

        trial.keep().unwrap();
        trial.take_back().unwrap();

        assert_eq!(Settings::read(&path).unwrap().screens["DP-1"], scaled(1.5));

        let _ = fs::remove_dir_all(&folder);
    }
}
