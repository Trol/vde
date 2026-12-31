use std::{
    ffi::{OsStr, OsString},
    fs, io,
    mem::MaybeUninit,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::{Path, PathBuf},
};

use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::inotify::{self, CreateFlags, WatchFlags},
    io::Errno,
};

use crate::{
    error::{Error, Result},
    lock::lock_of,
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
        let locks = self.names_of_locks();
        let mut changed = false;

        loop {
            match reader.next() {
                Ok(event) => {
                    let is_of_a_lock = event.file_name().is_some_and(|name| {
                        let name = OsStr::from_bytes(name.to_bytes());

                        locks.iter().any(|lock| lock == name)
                    });

                    changed |= !is_of_a_lock;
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

    fn names_of_locks(&self) -> Vec<OsString> {
        let real = fs::canonicalize(&self.path).ok();

        [Some(self.path.as_path()), real.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(|path| Some(lock_of(path).file_name()?.to_os_string()))
            .collect()
    }

    fn look_again(&self) -> Result<()> {
        let mut watched = Vec::new();

        loop {
            let folders = self.nearest_folders();

            if folders == watched {
                return Ok(());
            }

            for folder in &folders {
                self.look_at(folder)?;
            }

            watched = folders;
        }
    }

    fn nearest_folders(&self) -> Vec<PathBuf> {
        let real = fs::canonicalize(&self.path).ok();

        [Some(self.path.as_path()), real.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(Path::parent)
            .filter_map(|folder| folder.ancestors().find(|folder| folder.is_dir()))
            .map(Path::to_path_buf)
            .collect()
    }

    fn look_at(&self, folder: &Path) -> Result<()> {
        let added = inotify::add_watch(
            &self.changes,
            folder,
            WatchFlags::CLOSE_WRITE
                | WatchFlags::ATTRIB
                | WatchFlags::MOVED_FROM
                | WatchFlags::MOVED_TO
                | WatchFlags::CREATE
                | WatchFlags::DELETE
                | WatchFlags::DELETE_SELF
                | WatchFlags::MOVE_SELF
                | WatchFlags::ONLYDIR,
        );

        match added {
            Ok(_) | Err(Errno::NOENT | Errno::NOTDIR) => Ok(()),
            Err(errno) => Err(failed(&errno)),
        }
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
        os::unix::fs::{PermissionsExt, symlink},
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
    fn settings_behind_several_links_are_heard_of_when_any_of_them_leads_elsewhere() {
        let folder = env::temp_dir().join(format!("vde-watch-links-{}", process::id()));
        let path = folder.join("home/settings.toml");
        let between = folder.join("home/of-today");

        for name in ["home", "one", "two"] {
            fs::create_dir_all(folder.join(name)).unwrap();
        }

        for name in ["one", "two"] {
            fs::write(folder.join(name).join("kept.toml"), "version = 1\n").unwrap();
        }

        symlink(folder.join("one"), &between).unwrap();
        symlink(between.join("kept.toml"), &path).unwrap();

        let watch = Watch::over(path).unwrap();

        assert!(!watch.look().unwrap());

        fs::remove_file(&between).unwrap();
        symlink(folder.join("two"), &between).unwrap();

        assert!(watch.look().unwrap());

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn rules_that_are_taken_away_or_given_to_others_are_heard_of() {
        let folder = env::temp_dir().join(format!("vde-watch-rules-{}", process::id()));
        let rules = folder.join("vde");
        let path = rules.join("protocols.toml");

        fs::create_dir_all(&rules).unwrap();
        fs::write(&path, "").unwrap();

        let watch = Watch::over(path.clone()).unwrap();
        let heard = |what: &str| assert!(watch.look().unwrap(), "{what}");

        assert!(!watch.look().unwrap());

        fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
        heard("others may write the file");

        fs::set_permissions(&rules, fs::Permissions::from_mode(0o777)).unwrap();
        heard("others may write the folder");

        fs::rename(&path, folder.join("elsewhere")).unwrap();
        heard("the file is moved away");

        fs::rename(folder.join("elsewhere"), &path).unwrap();
        heard("the file comes back");

        fs::rename(&rules, folder.join("aside")).unwrap();
        heard("the folder is moved away");

        fs::rename(folder.join("aside"), &rules).unwrap();
        heard("the folder comes back");

        fs::remove_file(&path).unwrap();
        fs::remove_dir(&rules).unwrap();
        heard("the folder is removed");

        fs::create_dir(&rules).unwrap();
        fs::write(&path, "").unwrap();
        heard("both are made anew");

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
