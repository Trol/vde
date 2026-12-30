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
use vde_programs::{FOLDER, Mimes, Shelf};
use vde_toolkit::config::Icons;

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Theme {
    folders: String,
    name: Option<String>,
    is_on_dark: bool,
}

#[derive(Debug, Default)]
struct Asked {
    icons: Vec<Wanted>,
    previews: Vec<Wanted>,
    theme: Theme,
}

#[derive(Debug, Default)]
struct Kept {
    known: HashMap<Wanted, Option<Picture>>,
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

impl Kept {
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
        mimes: &Arc<Mimes>,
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

    pub fn dress(&self, icons: &Icons, is_on_dark: bool) {
        let theme = Theme {
            name: icons.theme.clone(),
            folders: icons.folders.clone(),
            is_on_dark,
        };
        let mut asked = self.asked.0.lock();

        if asked.theme != theme {
            asked.theme = theme;
            self.kept
                .borrow_mut()
                .known
                .retain(|wanted, _| matches!(wanted, Wanted::Preview { .. }));
        }
    }

    pub fn of(&self, wanted: Wanted) -> Option<Picture> {
        const MOST_WAITING: usize = 300;

        let mut kept = self.kept.borrow_mut();

        if let Some(picture) = kept.known.get(&wanted) {
            return picture.clone();
        }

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
        None
    }

    pub fn learn(&self, wanted: Wanted, picture: Option<Picture>) {
        let mut kept = self.kept.borrow_mut();

        if let (Wanted::Preview { .. }, Some(picture)) = (&wanted, &picture) {
            let bytes = picture.bytes.len();

            kept.previews.push_back((wanted.clone(), bytes));
            kept.bytes += bytes;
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
        let (wanted, theme) = {
            let mut asking = asked.0.lock();

            loop {
                if let Some(wanted) = asking.of(painter).pop() {
                    break (wanted, asking.theme.clone());
                }

                asked.1.wait(&mut asking);
            }
        };
        let picture = match &wanted {
            Wanted::Icon { name, side } => {
                let icons = icons.icons(theme.name.as_deref(), theme.is_on_dark);
                let folders = Some(theme.folders.as_str()).filter(|colour| !colour.is_empty());

                icons.colour_folders(folders);

                names_of(name, mimes)
                    .iter()
                    .find_map(|name| icons.drawn(name, *side))
            }

            Wanted::Preview { path, side, .. } => preview_of(path, *side),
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

fn preview_of(path: &Path, side: u32) -> Option<Picture> {
    const MOST_BYTES: u64 = 64 << 20;

    let about = fs::metadata(path).ok()?;

    if !about.is_file() || about.len() > MOST_BYTES {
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

    Some(vde_picture::scaled(&pixels, to).into())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use vde_core::{Pixels, Size};
    use vde_toolkit::config::Icons;

    use super::{Pictures, Wanted};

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

        pictures.dress(
            &Icons {
                theme: Some("other".to_owned()),
                ..Icons::default()
            },
            true,
        );
        assert_eq!(pictures.of(icon), None);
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
