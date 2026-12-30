use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use parking_lot::{Condvar, Mutex};
use vde_core::Picture;
use vde_programs::{Dress, FOLDER, Mimes, Shelf};
use vde_work::is_far_away;

use crate::{
    apart::{Apart, Next},
    files::Kinds,
    mounts,
};

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Wanted {
    Icon {
        name: String,
        side: u32,
    },
    Preview {
        path: PathBuf,
        changed: i64,
        side: u32,
    },
}

#[derive(Debug, Default)]
struct Asked {
    icons: Vec<Wanted>,
    dress: Dress,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum Subject {
    Icon(String),
    Preview(PathBuf, i64),
}

#[derive(Debug, Default)]
struct Kept {
    known: HashMap<Wanted, Option<Picture>>,
    drawn_last: HashMap<Subject, Wanted>,
    previews: VecDeque<(Wanted, usize)>,
    bytes: usize,
}

#[derive(Debug, Default)]
pub struct Pictures {
    kept: RefCell<Kept>,
    asked: Arc<(Mutex<Asked>, Condvar)>,
    previews: Apart<Wanted>,
}

impl Wanted {
    const fn side(&self) -> u32 {
        match self {
            Self::Icon { side, .. } | Self::Preview { side, .. } => *side,
        }
    }

    fn subject(&self) -> Subject {
        match self {
            Self::Icon { name, .. } => Subject::Icon(name.clone()),
            Self::Preview { path, changed, .. } => Subject::Preview(path.clone(), *changed),
        }
    }
}

impl Kept {
    fn meanwhile(&self, wanted: &Wanted) -> Option<Picture> {
        let last = self.drawn_last.get(&wanted.subject())?;

        self.known.get(last)?.clone()
    }

    fn make_room(&mut self) {
        const MOST_BYTES: usize = 192 << 20;

        while self.bytes > MOST_BYTES
            && let Some((oldest, bytes)) = self.previews.pop_front()
        {
            self.known.remove(&oldest);
            self.bytes -= bytes;
        }
    }
}

impl Pictures {
    pub fn drawn_by(
        mimes: &Arc<Kinds>,
        told: impl Fn(Wanted, Option<Picture>) -> bool + Clone + Send + 'static,
    ) -> Self {
        const MOST_HANDS_FOR_A_FILESYSTEM: usize = 3;

        let previews = told.clone();
        let pictures = Self {
            previews: Apart::worked(
                MOST_HANDS_FOR_A_FILESYSTEM,
                Next::Newest,
                mounts::looked_up,
                move |path, wanted: Wanted| {
                    let picture = preview_of(path, wanted.side(), is_far_away);

                    previews(wanted, picture)
                },
            ),
            ..Self::default()
        };
        let (asked, mimes) = (Arc::clone(&pictures.asked), Arc::clone(mimes));

        thread::spawn(move || draw_icons(&asked, &mimes, &told));
        pictures
    }

    pub fn dress(&self, dress: Dress) {
        let mut asked = self.asked.0.lock();

        if asked.dress != dress {
            asked.dress = dress;

            let mut kept = self.kept.borrow_mut();

            kept.known
                .retain(|wanted, _| matches!(wanted, Wanted::Preview { .. }));
            kept.drawn_last
                .retain(|subject, _| matches!(subject, Subject::Preview(..)));
        }
    }

    pub fn of(&self, wanted: Wanted) -> Option<Picture> {
        let mut kept = self.kept.borrow_mut();

        if let Some(picture) = kept.known.get(&wanted) {
            return picture.clone().or_else(|| kept.meanwhile(&wanted));
        }

        let meanwhile = kept.meanwhile(&wanted);

        kept.known.insert(wanted.clone(), None);

        match &wanted {
            Wanted::Icon { .. } => {
                self.asked.0.lock().icons.push(wanted);
                self.asked.1.notify_one();
            }

            Wanted::Preview { path, .. } => {
                if let Some(passed) = self.previews.ask(path.clone(), wanted) {
                    kept.known.remove(&passed);
                }
            }
        }

        meanwhile
    }

    pub fn learn(&self, wanted: Wanted, picture: Option<Picture>) {
        let mut kept = self.kept.borrow_mut();

        if let (Wanted::Preview { .. }, Some(picture)) = (&wanted, &picture) {
            let bytes = picture.bytes.len();

            kept.previews.push_back((wanted.clone(), bytes));
            kept.bytes += bytes;
        }

        if picture.is_some() {
            kept.drawn_last.insert(wanted.subject(), wanted.clone());
        }

        kept.known.insert(wanted, picture);
        kept.make_room();
    }

    pub fn forget_what_waits(&self) {
        let passed = self.previews.forget();
        let mut kept = self.kept.borrow_mut();

        for wanted in passed {
            kept.known.remove(&wanted);
        }
    }
}

fn draw_icons(
    asked: &(Mutex<Asked>, Condvar),
    mimes: &Mimes,
    told: &impl Fn(Wanted, Option<Picture>) -> bool,
) {
    let mut icons = Shelf::default();

    loop {
        let (wanted, dress) = {
            let mut asking = asked.0.lock();

            loop {
                if let Some(wanted) = asking.icons.pop() {
                    break (wanted, asking.dress.clone());
                }

                asked.1.wait(&mut asking);
            }
        };

        let picture = match &wanted {
            Wanted::Icon { name, side } => {
                let icons = icons.icons(&dress);

                names_of(name, mimes)
                    .iter()
                    .find_map(|name| icons.drawn(name, *side))
            }

            Wanted::Preview { .. } => None,
        };

        if !told(wanted, picture) {
            return;
        }
    }
}

fn names_of(name: &str, mimes: &Mimes) -> Vec<String> {
    if name == FOLDER {
        vec!["folder".to_owned(), "inode-directory".to_owned()]
    } else if name.contains('/') && !name.starts_with('/') {
        mimes.icons_of(name)
    } else {
        vec![name.to_owned()]
    }
}

fn preview_of(path: &Path, side: u32, is_far_away: impl Fn(&Path) -> bool) -> Option<Picture> {
    vde_picture::preview(path, side, is_far_away(path))
        .ok()
        .map(Into::into)
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        fs::{self, File},
        path::{Path, PathBuf},
        process,
        sync::{Arc, mpsc::channel},
        time::Duration,
    };

    use vde_core::{Pixels, Size};
    use vde_programs::Dress;

    use super::{Pictures, Wanted, preview_of};

    fn noise(side: i32) -> Pixels {
        let mut state = 1_u32;
        let mut pixels = Pixels::clear(Size {
            width: side,
            height: side,
        });

        for byte in &mut pixels.bytes {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (state >> 24) as u8;
        }

        pixels
    }

    #[test]
    fn a_large_picture_that_lies_far_away_is_not_read_for_a_preview() {
        let folder = env::temp_dir().join(format!("vde-files-far-{}", process::id()));
        let (small, large) = (folder.join("small.png"), folder.join("large.png"));

        fs::create_dir_all(&folder).unwrap();

        for (path, side) in [(&small, 16), (&large, 1200)] {
            vde_picture::write_a_png(&noise(side), File::create(path).unwrap()).unwrap();
        }

        assert!(fs::metadata(&large).unwrap().len() > 4 << 20);

        let (near, far) = (|_: &Path| false, |_: &Path| true);

        assert!(preview_of(&large, 32, near).is_some());
        assert!(preview_of(&large, 32, far).is_none());
        assert!(preview_of(&small, 32, far).is_some());

        fs::remove_dir_all(&folder).unwrap();
    }

    fn preview(changed: i64) -> Wanted {
        Wanted::Preview {
            path: PathBuf::from("/a"),
            changed,
            side: 1,
        }
    }

    #[test]
    fn a_preview_that_is_asked_for_is_made_and_told() {
        const PATIENCE: Duration = Duration::from_secs(10);

        let path = env::temp_dir().join(format!("vde-files-told-{}", process::id()));

        vde_picture::write_a_png(&noise(16), File::create(&path).unwrap()).unwrap();

        let (sender, told) = channel();
        let pictures = Pictures::drawn_by(&Arc::default(), move |wanted, picture| {
            sender.send((wanted, picture)).is_ok()
        });
        let wanted = Wanted::Preview {
            path: path.clone(),
            changed: 1,
            side: 8,
        };

        assert_eq!(pictures.of(wanted.clone()), None);

        let (what, picture) = told.recv_timeout(PATIENCE).unwrap();

        fs::remove_file(&path).unwrap();
        pictures.learn(what, picture);

        assert_eq!(pictures.of(wanted).unwrap().size.width, 8);
    }

    #[test]
    fn a_picture_is_asked_for_once_and_kept_until_the_theme_changes() {
        let pictures = Pictures::default();
        let icon = Wanted::Icon {
            name: "folder".to_owned(),
            side: 1,
        };
        let drawn = Pixels::clear(Size {
            width: 1,
            height: 1,
        });

        assert_eq!(pictures.of(icon.clone()), None);
        assert_eq!(pictures.of(icon.clone()), None);
        assert_eq!(pictures.asked.0.lock().icons.len(), 1);

        pictures.learn(icon.clone(), Some(drawn.into()));

        assert!(pictures.of(icon.clone()).is_some());

        pictures.dress(Dress {
            theme: Some("other".to_owned()),
            ..Dress::default()
        });

        assert_eq!(pictures.of(icon), None);
    }

    #[test]
    fn an_icon_wanted_at_a_new_size_is_shown_at_the_old_one_until_it_is_drawn() {
        let pictures = Pictures::default();
        let icon = |side| Wanted::Icon {
            name: "folder".to_owned(),
            side,
        };
        let drawn = |side| {
            Pixels::clear(Size {
                width: side,
                height: side,
            })
            .into()
        };
        let width = |wanted| pictures.of(wanted).map(|picture| picture.size.width);

        assert_eq!(width(icon(1)), None);

        pictures.learn(icon(1), Some(drawn(1)));

        assert_eq!(width(icon(2)), Some(1));
        assert_eq!(width(icon(2)), Some(1));
        assert_eq!(pictures.asked.0.lock().icons.len(), 2);

        pictures.learn(icon(2), Some(drawn(2)));

        assert_eq!(width(icon(2)), Some(2));
    }

    #[test]
    fn the_oldest_previews_make_room_for_new_ones() {
        let pictures = Pictures::default();
        let large = Size {
            width: 5000,
            height: 5000,
        };

        for changed in 0..3 {
            pictures.learn(preview(changed), Some(Pixels::clear(large).into()));
        }

        assert_eq!(pictures.of(preview(0)), None);
        assert!(pictures.of(preview(1)).is_some());
        assert!(pictures.of(preview(2)).is_some());
    }
}
