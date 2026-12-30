use std::{
    collections::{HashMap, HashSet},
    mem::MaybeUninit,
    os::fd::{AsFd, OwnedFd},
    path::PathBuf,
    sync::Arc,
    thread,
    time::Duration,
};

use parking_lot::Mutex;
use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::inotify::{self, CreateFlags, WatchFlags},
    io::Errno,
};

#[derive(Clone, Debug)]
pub struct Watch {
    changes: Arc<OwnedFd>,
    folders: Arc<Mutex<HashMap<i32, PathBuf>>>,
}

impl Watch {
    pub fn new(told: impl Fn(PathBuf) -> bool + Send + 'static) -> Option<Self> {
        let changes = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok()?;
        let watch = Self {
            changes: Arc::new(changes),
            folders: Arc::default(),
        };
        let watched = watch.clone();

        thread::spawn(move || watched.follow(told));
        Some(watch)
    }

    pub fn look_at(&self, folders: &[PathBuf]) {
        let wanted: HashSet<&PathBuf> = folders.iter().collect();
        let mut known = self.folders.lock();

        known.retain(|number, folder| {
            let stays = wanted.contains(folder);

            if !stays {
                let _ = inotify::remove_watch(&*self.changes, *number);
            }

            stays
        });

        for folder in wanted {
            let is_known = known.values().any(|known| known == folder);
            let watched = (!is_known).then(|| {
                inotify::add_watch(
                    &*self.changes,
                    folder,
                    WatchFlags::CREATE
                        | WatchFlags::DELETE
                        | WatchFlags::MOVED_FROM
                        | WatchFlags::MOVED_TO
                        | WatchFlags::CLOSE_WRITE
                        | WatchFlags::ATTRIB
                        | WatchFlags::DELETE_SELF
                        | WatchFlags::MOVE_SELF,
                )
            });

            if let Some(Ok(number)) = watched {
                known.insert(number, folder.clone());
            }
        }
    }

    fn follow(&self, told: impl Fn(PathBuf) -> bool) {
        const AT_REST: Duration = Duration::from_millis(120);

        loop {
            let mut polled = [PollFd::from_borrowed_fd(
                self.changes.as_fd(),
                PollFlags::IN,
            )];

            match poll(&mut polled, None) {
                Ok(_) => {}
                Err(Errno::INTR) => continue,
                Err(_) => return,
            }

            thread::sleep(AT_REST);

            for folder in self.changed() {
                if !told(folder) {
                    return;
                }
            }
        }
    }

    fn changed(&self) -> HashSet<PathBuf> {
        let mut room = [MaybeUninit::uninit(); 8192];

        let mut reader = inotify::Reader::new(&*self.changes, &mut room);
        let folders = self.folders.lock();
        let mut changed = HashSet::new();

        loop {
            match reader.next() {
                Ok(event) => changed.extend(folders.get(&event.wd()).cloned()),
                Err(Errno::INTR) => {}
                Err(_) => return changed,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process, sync::mpsc::channel, time::Duration};

    use super::Watch;

    #[test]
    fn a_folder_that_changes_is_told_of_until_it_is_looked_at_no_more() {
        const LONG: Duration = Duration::from_secs(5);
        const A_WHILE: Duration = Duration::from_millis(400);

        let folder = env::temp_dir().join(format!("vde-watch-{}", process::id()));
        let (says, told) = channel();

        fs::create_dir_all(&folder).unwrap();

        let watch = Watch::new(move |folder| says.send(folder).is_ok()).unwrap();

        watch.look_at(std::slice::from_ref(&folder));
        fs::write(folder.join("a"), "a").unwrap();

        assert_eq!(told.recv_timeout(LONG), Ok(folder.clone()));

        watch.look_at(&[]);
        fs::write(folder.join("b"), "b").unwrap();

        assert!(told.recv_timeout(A_WHILE).is_err());

        fs::remove_dir_all(&folder).unwrap();
    }
}
