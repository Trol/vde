use std::{
    cell::RefCell,
    collections::HashMap,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use vde_work::Mounts;

use crate::{
    apart::{Apart, Next},
    telling::counted,
};

const HIDES: &[u8] = b".";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub shown: usize,
    pub hidden: usize,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Counted {
    pub path: PathBuf,
    pub changed: i64,
}

#[derive(Debug, Default)]
pub struct Counts {
    known: RefCell<HashMap<Counted, Option<Count>>>,
    asks: Apart<Counted>,
}

impl Count {
    pub fn told(self, shows_hidden: bool) -> String {
        counted(self.shown + if shows_hidden { self.hidden } else { 0 })
    }
}

impl Counts {
    pub fn made_by(told: impl Fn(Counted, Option<Count>) -> bool + Clone + Send + 'static) -> Self {
        const MOST_HANDS_FOR_A_FILESYSTEM: usize = 1;

        Self {
            asks: Apart::worked(
                MOST_HANDS_FOR_A_FILESYSTEM,
                Next::Oldest,
                Mounts::looked_up,
                move |path, wanted| told(wanted, count_in(path).ok()),
            ),
            ..Self::default()
        }
    }

    pub fn of(&self, path: PathBuf, changed: i64) -> Option<Count> {
        let wanted = Counted { path, changed };

        let mut known = self.known.borrow_mut();

        if let Some(count) = known.get(&wanted) {
            return *count;
        }

        known.insert(wanted.clone(), None);

        if let Some(passed) = self.asks.ask(wanted.path.clone(), wanted) {
            known.remove(&passed);
        }

        None
    }

    pub fn forget_what_waits(&self) {
        let passed = self.asks.forget();
        let mut known = self.known.borrow_mut();

        for counted in passed {
            known.remove(&counted);
        }
    }

    pub fn learn(&self, counted: Counted, count: Option<Count>) {
        self.known.borrow_mut().insert(counted, count);
    }
}

fn count_in(path: &Path) -> io::Result<Count> {
    let mut count = Count::default();

    for entry in fs::read_dir(path)? {
        if entry?.file_name().as_bytes().starts_with(HIDES) {
            count.hidden += 1;
        } else {
            count.shown += 1;
        }
    }

    Ok(count)
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, sync::mpsc::channel, time::Duration};

    use super::{Count, Counts};

    #[test]
    fn a_folder_is_counted_once_and_told_when_it_is() {
        const PATIENCE: Duration = Duration::from_secs(10);

        let (sender, told) = channel();
        let counts = Counts::made_by(move |counted, count| sender.send((counted, count)).is_ok());
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"));

        assert_eq!(counts.of(folder.clone(), 1), None);
        assert_eq!(counts.of(folder.clone(), 1), None);

        let (counted, count) = told.recv_timeout(PATIENCE).unwrap();

        counts.learn(counted, count);

        assert!(counts.of(folder, 1).unwrap().shown >= 2);
        assert!(told.try_recv().is_err());
    }

    #[test]
    fn a_count_that_is_no_longer_waited_for_is_dropped_and_asked_again() {
        let counts = Counts::default();
        let folder = PathBuf::from("/a");

        counts.of(folder.clone(), 1);
        counts.forget_what_waits();
        counts.of(folder.clone(), 1);
        counts.of(folder, 1);

        assert_eq!(counts.asks.forget().len(), 1);
    }

    #[test]
    fn what_is_hidden_counts_only_while_it_is_shown() {
        let count = Count {
            shown: 1,
            hidden: 2,
        };

        assert_eq!(count.told(false), "1 item");
        assert_eq!(count.told(true), "3 items");
    }
}
