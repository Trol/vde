use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread::{self, JoinHandle},
    time::Duration,
};

use vde_toolkit::config::{self, Lock};

use crate::{error::Error, orders::Orders};

#[derive(Clone, Debug)]
pub enum Kept {
    Settings(config::Files),
    Orders(Orders),
}

#[derive(Debug)]
pub struct Keeper {
    keeps: Option<Sender<Kept>>,
    writer: Option<JoinHandle<()>>,
}

impl Keeper {
    pub fn writing(orders: Option<PathBuf>, told: impl Fn(Error) + Send + 'static) -> Self {
        let (keeps, kept) = channel();
        let writer = thread::spawn(move || write_once_at_rest(&kept, orders, &told));

        Self {
            keeps: Some(keeps),
            writer: Some(writer),
        }
    }

    pub fn keep(&self, kept: Kept) {
        if let Some(keeps) = &self.keeps {
            let _ = keeps.send(kept);
        }
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.keeps = None;

        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn write_once_at_rest(kept: &Receiver<Kept>, orders: Option<PathBuf>, told: &impl Fn(Error)) {
    const AT_REST: Duration = Duration::from_millis(300);

    while let Ok(first) = kept.recv() {
        let mut settings = None;
        let mut of_folders = None;
        let mut next = Ok(first);

        while let Ok(now) = next {
            match now {
                Kept::Settings(files) => settings = Some(files),
                Kept::Orders(now) => of_folders = Some(now),
            }

            next = kept.recv_timeout(AT_REST);
        }

        if let Some(files) = settings
            && let Err(error) = Lock::on_settings().and_then(|lock| keep_files(&lock, &files))
        {
            told(Error::ViewNotKept {
                source: Box::new(error),
            });
        }

        if let Some((changed, path)) = of_folders.zip(orders.as_ref())
            && let Err(source) = changed.write_to(path)
        {
            told(Error::OrdersNotKept { source });
        }

        if matches!(next, Err(RecvTimeoutError::Disconnected)) {
            return;
        }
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
