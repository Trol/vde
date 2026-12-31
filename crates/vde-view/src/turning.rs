use std::{
    collections::HashMap,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Sender, channel},
    },
    thread,
};

pub use vde_picture::Side;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Asked,
    TakenBack,
}

#[derive(Clone, Debug)]
pub struct Turned {
    pub path: PathBuf,
    pub side: Side,
    pub why: Why,
    pub changed: std::result::Result<i64, Arc<vde_picture::Error>>,
}

#[derive(Debug, Default)]
pub struct Turner {
    asks: Option<Sender<(PathBuf, Side, Why)>>,
    awaited: HashMap<PathBuf, usize>,
}

impl Turner {
    pub fn begin(&mut self, told: impl Fn(Turned) -> bool + Send + 'static) {
        let (asks, asked) = channel::<(PathBuf, Side, Why)>();

        self.asks = Some(asks);

        thread::spawn(move || {
            for (path, side, why) in asked {
                let changed = vde_picture::turn_the_file(&path, side)
                    .map(|()| fs::metadata(&path).map_or(0, |about| about.mtime()))
                    .map_err(Arc::new);

                told(Turned {
                    path,
                    side,
                    why,
                    changed,
                });
            }
        });
    }

    pub fn turn(&mut self, path: PathBuf, side: Side, why: Why) {
        let Some(asks) = &self.asks else {
            return;
        };

        *self.awaited.entry(path.clone()).or_default() += 1;

        let _ = asks.send((path, side, why));
    }

    pub fn is_awaited(&self, path: &Path) -> bool {
        self.awaited.contains_key(path)
    }

    pub fn has_turned(&mut self, path: &Path) {
        if let Some(count) = self.awaited.get_mut(path) {
            *count -= 1;

            if *count == 0 {
                self.awaited.remove(path);
            }
        }
    }
}

pub const fn back(side: Side) -> Side {
    match side {
        Side::Right => Side::Left,
        Side::Left => Side::Right,
    }
}
