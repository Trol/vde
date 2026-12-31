use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use crate::{
    error::{Error, Result},
    lock::Lock,
    screens::Screen,
    settings::{Settings, place},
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

    pub fn of(settings: &Path) -> Self {
        const BEFORE: &str = "screens-before.toml";

        Self {
            settings: settings.to_path_buf(),
            before: settings.with_file_name(BEFORE),
        }
    }

    pub fn is_on(&self) -> bool {
        self.before.exists()
    }

    pub fn held(&self) -> Result<BTreeMap<String, Screen>> {
        Ok(Settings::read(&self.before)?.screens)
    }

    pub fn begin(&self, before: &BTreeMap<String, Screen>) -> Result<()> {
        if self.is_on() {
            return Ok(());
        }

        let text = Settings {
            screens: before.clone(),
            ..Settings::default()
        }
        .edited(&self.before, "")?;

        replaced(&self.before, &text).map_err(|source| Error::Write {
            path: self.before.clone(),
            source,
        })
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

        let lock = Lock::on(&self.settings)?;

        if !self.is_on() {
            return Ok(());
        }

        let before = Settings::read(&self.before)?.screens;

        lock.change(|settings| {
            for (name, screen) in &mut settings.screens {
                if !before.contains_key(name) {
                    *screen = Screen::default();
                }
            }

            settings.screens.extend(before);
        })?;
        self.keep()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap, env, fs, os::unix::fs::PermissionsExt, process, thread,
        time::Duration,
    };

    use super::Trial;
    use crate::{Error, Lock, screens::Screen, settings::Settings};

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

        assert!(trial.held().unwrap().is_empty());

        trial.begin(&before.screens).unwrap();

        assert_eq!(trial.held().unwrap(), before.screens);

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

    #[test]
    fn begin_leaves_either_no_file_or_a_whole_one() {
        let folder = env::temp_dir().join(format!("vde-trial-whole-{}", process::id()));
        let path = folder.join("settings.toml");
        let trial = Trial::of(&path);
        let screen = Screen {
            scale: Some(1.5),
            ..Screen::default()
        };
        let before = BTreeMap::from([("DP-1".to_owned(), screen.clone())]);

        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();

        let failed = trial.begin(&before);

        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();

        assert!(matches!(failed, Err(Error::Write { .. })));
        assert!(!trial.is_on());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);

        trial.begin(&before).unwrap();

        assert!(trial.is_on());
        assert_eq!(Settings::read(&trial.before).unwrap().screens, before);

        trial.keep().unwrap();
        trial.begin(&BTreeMap::new()).unwrap();

        assert!(trial.is_on());
        assert!(Settings::read(&trial.before).unwrap().screens.is_empty());

        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn take_back_waits_for_the_lock_and_keeps_other_changes() {
        let folder = env::temp_dir().join(format!("vde-trial-lock-{}", process::id()));
        let path = folder.join("settings.toml");
        let trial = Trial::of(&path);
        let scaled = Screen {
            scale: Some(1.5),
            ..Screen::default()
        };
        let before = BTreeMap::from([("DP-1".to_owned(), scaled.clone())]);

        Settings::change_at(&path, |settings| {
            settings.screens = before.clone();
        })
        .unwrap();
        trial.begin(&before).unwrap();
        Settings::change_at(&path, |settings| {
            settings.screens.get_mut("DP-1").unwrap().is_on = false;
        })
        .unwrap();

        let held = Lock::on(&path).unwrap();
        let taking = thread::spawn(move || trial.take_back().unwrap());

        thread::sleep(Duration::from_millis(40));
        held.change(|settings| settings.desks.count = 8).unwrap();
        drop(held);

        taking.join().unwrap();

        let now = Settings::read(&path).unwrap();

        assert_eq!(now.screens["DP-1"], scaled);
        assert_eq!(now.desks.count, 8);

        let _ = fs::remove_dir_all(&folder);
    }
}
