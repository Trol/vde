use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use parking_lot::{Condvar, Mutex};
use vde_core::{Picture, Size};
use vde_programs::{Dress, FOLDER, Mimes, Shelf};
use vde_work::is_far_away;

use crate::files::Kinds;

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
    previews: Vec<Wanted>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Painter {
    OfIcons,
    OfPreviews,
}

#[derive(Debug, Default)]
pub struct Pictures {
    kept: RefCell<Kept>,
    asked: Arc<(Mutex<Asked>, Condvar)>,
}

impl Asked {
    const fn of(&mut self, painter: Painter) -> &mut Vec<Wanted> {
        match painter {
            Painter::OfIcons => &mut self.icons,
            Painter::OfPreviews => &mut self.previews,
        }
    }
}

impl Wanted {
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
        const PAINTERS: [Painter; 4] = [
            Painter::OfIcons,
            Painter::OfPreviews,
            Painter::OfPreviews,
            Painter::OfPreviews,
        ];

        let pictures = Self::default();

        for painter in PAINTERS {
            let (asked, mimes, told) =
                (Arc::clone(&pictures.asked), Arc::clone(mimes), told.clone());

            thread::spawn(move || paint(painter, &asked, &mimes, &told));
        }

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
        const MOST_WAITING: usize = 300;

        let mut kept = self.kept.borrow_mut();

        if let Some(picture) = kept.known.get(&wanted) {
            return picture.clone().or_else(|| kept.meanwhile(&wanted));
        }

        let meanwhile = kept.meanwhile(&wanted);

        kept.known.insert(wanted.clone(), None);

        let mut asked = self.asked.0.lock();

        if matches!(wanted, Wanted::Icon { .. }) {
            asked.icons.push(wanted);
        } else {
            asked.previews.push(wanted);
        }

        if asked.previews.len() > MOST_WAITING {
            let passed = asked.previews.remove(0);

            kept.known.remove(&passed);
        }

        self.asked.1.notify_all();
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
        let passed = std::mem::take(&mut self.asked.0.lock().previews);
        let mut kept = self.kept.borrow_mut();

        for wanted in passed {
            kept.known.remove(&wanted);
        }
    }
}

fn paint(
    painter: Painter,
    asked: &(Mutex<Asked>, Condvar),
    mimes: &Mimes,
    told: &impl Fn(Wanted, Option<Picture>) -> bool,
) {
    let mut icons = Shelf::default();

    loop {
        let (wanted, dress) = {
            let mut asking = asked.0.lock();

            loop {
                if let Some(wanted) = asking.of(painter).pop() {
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

            Wanted::Preview { path, side, .. } => preview_of(path, *side, is_far_away),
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
    const MOST_BYTES: u64 = 64 << 20;
    const MOST_BYTES_FAR_AWAY: u64 = 4 << 20;

    let about = fs::metadata(path).ok()?;
    let most = if is_far_away(path) {
        MOST_BYTES_FAR_AWAY
    } else {
        MOST_BYTES
    };

    if !about.is_file() || about.len() > most {
        return None;
    }

    let pixels = vde_picture::read(path, side).ok()?;
    let Size { width, height } = pixels.size;

    let longest = i64::from(width.max(height).max(1));
    let side = i64::from(side);

    let fitting = |length: i32| ((i64::from(length) * side / longest) as i32).max(1);

    if longest <= side {
        return Some(pixels.into());
    }

    let to = Size {
        width: fitting(width),
        height: fitting(height),
    };

    Some(vde_core::scaled(&pixels, to).into())
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        fs::{self, File},
        path::{Path, PathBuf},
        process,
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
