use std::{
    cell::RefCell,
    collections::HashMap,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::mpsc::{Sender, channel},
    thread,
};

use crate::telling::counted;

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
    asks: Option<Sender<Counted>>,
}

impl Count {
    pub fn told(self, shows_hidden: bool) -> String {
        counted(self.shown + if shows_hidden { self.hidden } else { 0 })
    }
}

impl Counts {
    pub fn made_by(told: impl Fn(Counted, Option<Count>) -> bool + Send + 'static) -> Self {
        let (asks, asked) = channel::<Counted>();

        thread::spawn(move || {
            for wanted in asked {
                let count = count_in(&wanted.path).ok();

                if !told(wanted, count) {
                    return;
                }
            }
        });

        Self {
            asks: Some(asks),
            ..Self::default()
        }
    }

    pub fn of(&self, path: PathBuf, changed: i64) -> Option<Count> {
        let wanted = Counted { path, changed };

        if let Some(known) = self.known.borrow().get(&wanted) {
            return *known;
        }

        if let Some(asks) = &self.asks {
            let _ = asks.send(wanted.clone());
        }

        self.known.borrow_mut().insert(wanted, None);
        None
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
    fn what_is_hidden_counts_only_while_it_is_shown() {
        let count = Count {
            shown: 1,
            hidden: 2,
        };

        assert_eq!(count.told(false), "1 item");
        assert_eq!(count.told(true), "3 items");
    }
}
