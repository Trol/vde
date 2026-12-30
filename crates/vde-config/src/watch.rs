use std::{
    ffi::{OsStr, OsString},
    fs, io,
    mem::MaybeUninit,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::{Component, Path, PathBuf},
};

use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags},
    io::Errno,
};

use crate::{
    error::{Error, Result},
    settings::place,
};

#[derive(Debug)]
pub struct Watch {
    changes: OwnedFd,
    path: PathBuf,
}

impl AsFd for Watch {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.changes.as_fd()
    }
}

impl Watch {
    pub fn new() -> Result<Self> {
        Self::over(place()?)
    }

    pub fn over(path: PathBuf) -> Result<Self> {
        let changes = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)
            .map_err(|errno| failed(&errno))?;
        let watch = Self { changes, path };

        watch.look_again()?;
        Ok(watch)
    }

    pub fn wait(&self) -> Result<()> {
        loop {
            let mut polled = [PollFd::new(&self.changes, PollFlags::IN)];

            match poll(&mut polled, None) {
                Ok(_) => {
                    if self.look()? {
                        return Ok(());
                    }
                }

                Err(Errno::INTR) => {}
                Err(errno) => return Err(failed(&errno)),
            }
        }
    }

    pub fn look(&self) -> Result<bool> {
        let mut room = [MaybeUninit::uninit(); 4096];

        let mut reader = inotify::Reader::new(&self.changes, &mut room);
        let (files, folders) = self.watched_names();
        let mut changed = false;

        loop {
            match reader.next() {
                Ok(event) => {
                    let is_relevant = event.file_name().is_none_or(|name| {
                        let name = OsStr::from_bytes(name.to_bytes());
                        let list = if event.events().contains(ReadFlags::ISDIR) {
                            &folders
                        } else {
                            &files
                        };

                        list.iter().any(|known| known.as_os_str() == name)
                    });

                    changed |= is_relevant;
                }

                Err(Errno::INTR) => {}

                Err(Errno::AGAIN) => {
                    self.look_again()?;
                    return Ok(changed);
                }

                Err(errno) => return Err(failed(&errno)),
            }
        }
    }

    fn watched_names(&self) -> (Vec<OsString>, Vec<OsString>) {
        let real = fs::canonicalize(&self.path).ok();
        let mut files = Vec::new();
        let mut folders = Vec::new();

        for target in [Some(self.path.as_path()), real.as_deref()]
            .into_iter()
            .flatten()
        {
            if let Some(name) = target.file_name() {
                files.push(name.to_os_string());
            }

            if let Some(parent) = target.parent() {
                for component in parent.components() {
                    if let Component::Normal(name) = component {
                        folders.push(name.to_os_string());
                    }
                }
            }
        }

        (files, folders)
    }

    fn look_again(&self) -> Result<()> {
        let real = fs::canonicalize(&self.path).ok();
        let folders = [Some(self.path.as_path()), real.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(Path::parent)
            .filter_map(|folder| folder.ancestors().find(|folder| folder.is_dir()));

        for folder in folders {
            inotify::add_watch(
                &self.changes,
                folder,
                WatchFlags::CLOSE_WRITE
                    | WatchFlags::MOVED_TO
                    | WatchFlags::CREATE
                    | WatchFlags::DELETE
                    | WatchFlags::ONLYDIR,
            )
            .map_err(|errno| failed(&errno))?;
        }

        Ok(())
    }
}

fn failed(errno: &Errno) -> Error {
    Error::Watch {
        source: io::Error::from(*errno),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        path::PathBuf,
        process,
        sync::mpsc::{Receiver, channel},
        thread,
        time::Duration,
    };

    use super::Watch;
    use crate::{Lock, Settings};

    const PATIENCE: Duration = Duration::from_secs(5);

    fn heard(path: PathBuf) -> Receiver<()> {
        let watch = Watch::over(path).unwrap();
        let (sender, changes) = channel();

        thread::spawn(
            move || {
                while watch.wait().is_ok() && sender.send(()).is_ok() {}
            },
        );
        changes
    }

    #[test]
    fn a_change_is_heard_even_where_there_was_no_folder_yet() {
        let folder = env::temp_dir().join(format!("vde-watch-{}", process::id()));
        let path = folder.join("vde/settings.toml");

        fs::create_dir_all(&folder).unwrap();

        let changes = heard(path.clone());

        fs::create_dir(folder.join("vde")).unwrap();
        changes.recv_timeout(PATIENCE).unwrap();

        for text in ["first", "second"] {
            while changes.try_recv().is_ok() {}

            fs::write(&path, text).unwrap();
            changes.recv_timeout(PATIENCE).unwrap();
        }

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_lock_file_beside_the_settings_is_not_taken_for_a_change() {
        let folder = env::temp_dir().join(format!("vde-watch-lock-{}", process::id()));
        let path = folder.join("settings.toml");

        fs::create_dir_all(&folder).unwrap();
        fs::write(&path, "version = 1\n").unwrap();

        let changes = heard(path.clone());
        let direct = Watch::over(path.clone()).unwrap();
        let held = Lock::on(&path).unwrap();

        drop(held);

        assert!(!direct.look().unwrap());
        assert!(changes.recv_timeout(Duration::from_millis(150)).is_err());

        Settings::change_at(&path, |settings| settings.desks.count = 6).unwrap();

        assert!(direct.look().unwrap());

        changes.recv_timeout(PATIENCE).unwrap();

        fs::remove_dir_all(&folder).unwrap();
    }
}
