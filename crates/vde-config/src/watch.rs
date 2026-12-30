use std::{
    fs, io,
    mem::MaybeUninit,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    path::{Path, PathBuf},
};

use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::inotify::{self, CreateFlags, WatchFlags},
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
                Ok(_) => return self.look(),
                Err(Errno::INTR) => {}
                Err(errno) => return Err(failed(&errno)),
            }
        }
    }

    pub fn look(&self) -> Result<()> {
        let mut room = [MaybeUninit::uninit(); 4096];

        let mut reader = inotify::Reader::new(&self.changes, &mut room);

        loop {
            match reader.next() {
                Ok(_) | Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => return self.look_again(),
                Err(errno) => return Err(failed(&errno)),
            }
        }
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
}
