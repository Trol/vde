use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use vde_programs::Openers;
use vde_toolkit::{
    Resting,
    config::{self, Lock},
};
use vde_work::Orders;

use crate::{error::Error, places};

#[derive(Clone, Debug)]
pub enum Kept {
    Settings(config::Files),
    Orders(Orders),
    Favourite {
        path: PathBuf,
        is_kept: bool,
    },
    Usual {
        kind: String,
        program: String,
        list: Option<PathBuf>,
    },
}

#[derive(Debug)]
pub struct Keeper {
    resting: Resting<Kept>,
}

impl Keeper {
    pub fn writing(orders: Option<PathBuf>, told: impl Fn(Error) + Send + 'static) -> Self {
        const AT_REST: Duration = Duration::from_millis(300);

        Self {
            resting: Resting::after(AT_REST, move |waiting| {
                write(waiting, orders.as_deref(), &told);
            }),
        }
    }

    pub fn keep(&self, kept: Kept) {
        self.resting.keep(kept);
    }
}

fn write(waiting: Vec<Kept>, orders: Option<&Path>, told: &impl Fn(Error)) {
    let mut settings = None;
    let mut of_folders = None;

    for kept in waiting {
        match kept {
            Kept::Settings(files) => settings = Some(files),
            Kept::Orders(now) => of_folders = Some(now),

            Kept::Favourite { path, is_kept } => {
                if let Err(source) = places::write_a_favourite(&path, is_kept) {
                    told(Error::NotKept { source });
                }
            }

            Kept::Usual {
                kind,
                program,
                list,
            } => {
                let mut openers = Openers::default();

                let made = match list {
                    Some(list) => openers.make_usual_in(&list, &[&kind], &program),
                    None => openers.make_usual(&kind, &program),
                };

                if let Err(source) = made {
                    told(Error::UsualNotKept { source });
                }
            }
        }
    }

    if let Some(files) = settings
        && let Err(error) = Lock::on_settings().and_then(|lock| keep_files(&lock, &files))
    {
        told(Error::ViewNotKept {
            source: Box::new(error),
        });
    }

    if let Some((changed, path)) = of_folders.zip(orders)
        && let Err(source) = changed.write_to(path)
    {
        told(Error::OrdersNotKept { source });
    }
}

fn keep_files(lock: &Lock, files: &config::Files) -> config::Result<()> {
    let mut settings = lock.read()?;

    if settings.files == *files {
        return Ok(());
    }

    settings.files = files.clone();
    lock.write(&settings)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use vde_toolkit::config::{Files, Lock, Settings};

    use super::keep_files;

    #[test]
    fn only_files_settings_are_written_and_nothing_when_unchanged() {
        let folder = env::temp_dir().join(format!("vde-files-keep-{}", process::id()));
        let path = folder.join("settings.toml");
        let usual = Files::default();

        keep_files(&Lock::on(&path).unwrap(), &usual).unwrap();

        assert!(!path.exists());

        Settings::change_at(&path, |settings| {
            settings.desks.count = 7;
        })
        .unwrap();

        let changed = Files {
            shows_hidden: true,
            ..usual
        };

        keep_files(&Lock::on(&path).unwrap(), &changed).unwrap();

        let now = Settings::read(&path).unwrap();

        assert_eq!(now.desks.count, 7);
        assert!(now.files.shows_hidden);

        let _ = fs::remove_dir_all(&folder);
    }
}
