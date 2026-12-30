use std::{collections::VecDeque, io, sync::Arc};

use vde_core::{Picture, Pixels, Size, path_of};
use vde_toolkit::wayland::{Copied, News};

use crate::pinned::Pinned;

const PLAIN: [&str; 4] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
];
const FILES: &str = "text/uri-list";
const SIDE: u32 = 384;

#[derive(Clone, Debug)]
pub struct Kept {
    pub copied: Arc<Copied>,
    pub what: What,
    pub is_pinned: bool,
}

#[derive(Clone, Debug)]
pub enum What {
    Text {
        start: String,
        lines: usize,
    },
    Files {
        first: String,
        others: usize,
        seen: Option<Picture>,
    },
    Picture {
        seen: Option<Picture>,
        size: Size,
    },
    Other {
        kind: String,
    },
}

#[derive(Debug)]
pub enum Heard {
    Copied(Kept),
    NotToBeKept,
    Gone,
}

#[derive(Debug)]
pub struct Shelf {
    latest_first: VecDeque<Kept>,
    is_kept_as_it_is: bool,
    pinned: Pinned,
}

impl Default for Shelf {
    fn default() -> Self {
        Self::with(Pinned::default())
    }
}

impl Kept {
    fn of(copied: Arc<Copied>, is_pinned: bool) -> Self {
        Self {
            what: What::of(&copied),
            copied,
            is_pinned,
        }
    }
}

impl Heard {
    pub fn of(news: News) -> Self {
        match news {
            News::Copied(copied) => Self::Copied(Kept::of(copied, false)),
            News::NotToBeKept => Self::NotToBeKept,
            News::Gone => Self::Gone,
        }
    }
}

impl What {
    fn of(copied: &Copied) -> Self {
        if let Some(list) = copied.of(FILES) {
            let list = String::from_utf8_lossy(list);
            let mut files = list.lines().filter_map(|line| path_of(line.trim()));

            if let Some(first) = files.next() {
                return Self::Files {
                    first: first
                        .file_name()
                        .unwrap_or(first.as_os_str())
                        .to_string_lossy()
                        .into_owned(),
                    others: files.count(),
                    seen: seen_in(copied).map(|(seen, _)| seen).or_else(|| {
                        let whole = vde_picture::read(&first, SIDE).ok()?;

                        Some(small(&whole, SIDE as i32).into())
                    }),
                };
            }
        }

        let text = PLAIN
            .into_iter()
            .find_map(|kind| copied.of(kind))
            .map(String::from_utf8_lossy)
            .filter(|text| !text.trim().is_empty());

        if let Some(text) = text {
            const LONGEST: usize = 400;

            let filled = || text.lines().filter(|line| !line.trim().is_empty());
            let start = filled().collect::<Vec<_>>().join("\n");

            return Self::Text {
                start: start.chars().take(LONGEST).collect(),
                lines: filled().count(),
            };
        }

        if let Some((seen, size)) = seen_in(copied) {
            return Self::Picture {
                seen: Some(seen),
                size,
            };
        }

        Self::Other {
            kind: copied
                .kinds
                .first()
                .map(|(kind, _)| kind.clone())
                .unwrap_or_default(),
        }
    }
}

impl Shelf {
    fn with(pinned: Pinned) -> Self {
        let latest_first = pinned
            .latest_first()
            .into_iter()
            .map(|copied| Kept::of(copied, true))
            .collect();

        Self {
            latest_first,
            is_kept_as_it_is: true,
            pinned,
        }
    }

    pub fn hears(&mut self, heard: Heard, most: usize) -> Option<Arc<Copied>> {
        match heard {
            Heard::NotToBeKept => {
                self.is_kept_as_it_is = true;
                None
            }

            Heard::Copied(kept) => {
                self.is_kept_as_it_is = false;
                self.put(kept);
                self.holds_at_most(most);
                None
            }

            Heard::Gone if self.is_kept_as_it_is => None,
            Heard::Gone => self.last(),
        }
    }

    pub fn last(&self) -> Option<Arc<Copied>> {
        self.latest_first
            .front()
            .filter(|_| !self.is_kept_as_it_is)
            .map(|kept| Arc::clone(&kept.copied))
    }

    fn put(&mut self, kept: Kept) {
        let known = self.taken_out(&kept.copied);

        self.latest_first.push_front(known.unwrap_or(kept));
    }

    fn taken_out(&mut self, copied: &Arc<Copied>) -> Option<Kept> {
        self.latest_first
            .iter()
            .position(|kept| kept.copied == *copied)
            .and_then(|at| self.latest_first.remove(at))
    }

    pub fn holds_at_most(&mut self, count: usize) {
        const MOST_BYTES: usize = 128 << 20;

        let (mut others, mut bytes) = (0, 0);

        self.latest_first.retain(|kept| {
            let is_the_last = others == 0;

            if kept.is_pinned {
                return true;
            }

            others += 1;
            bytes += kept.copied.size();
            is_the_last || others <= count && bytes <= MOST_BYTES
        });
    }

    pub fn takes_out(&mut self, copied: &Arc<Copied>) {
        self.is_kept_as_it_is = false;

        let kept = self
            .taken_out(copied)
            .unwrap_or_else(|| Kept::of(Arc::clone(copied), false));

        self.latest_first.push_front(kept);
    }

    pub fn clear(&mut self) {
        self.is_kept_as_it_is = true;
        self.latest_first.retain(|kept| kept.is_pinned);
    }

    pub fn turn_the_pin(&mut self, copied: &Arc<Copied>) -> io::Result<()> {
        let Some(kept) = self
            .latest_first
            .iter_mut()
            .find(|kept| kept.copied == *copied)
        else {
            return Ok(());
        };

        if kept.is_pinned {
            self.pinned.forget(copied)?;
        } else {
            self.pinned.keep(copied)?;
        }

        kept.is_pinned = !kept.is_pinned;
        Ok(())
    }

    pub fn takes_away(&mut self, copied: &Arc<Copied>) -> io::Result<bool> {
        let was_given = self.last().as_ref() == Some(copied);

        self.latest_first.retain(|kept| kept.copied != *copied);
        self.is_kept_as_it_is |= was_given;
        self.pinned.forget(copied)?;
        Ok(was_given)
    }

    pub fn all(&self) -> Vec<Kept> {
        self.latest_first.iter().cloned().collect()
    }
}

fn seen_in(copied: &Copied) -> Option<(Picture, Size)> {
    let (_, bytes) = copied
        .kinds
        .iter()
        .find(|(kind, _)| kind.starts_with("image/"))?;
    let whole = vde_picture::decoded(bytes, SIDE).ok()?;

    Some((small(&whole, SIDE as i32).into(), whole.size))
}

fn small(whole: &Pixels, side: i32) -> Pixels {
    let Size { width, height } = whole.size;

    let longest = width.max(height).max(side);
    let of = |length: i32| (length * side / longest).max(1);

    vde_picture::scaled(
        whole,
        Size {
            width: of(width),
            height: of(height),
        },
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use vde_toolkit::wayland::{Copied, News};

    use super::{Heard, Pinned, Shelf, What};

    fn copied(kind: &str, said: &str) -> Arc<Copied> {
        Arc::new(Copied {
            kinds: vec![(kind.to_owned(), said.as_bytes().to_vec())],
        })
    }

    fn text(said: &str) -> Arc<Copied> {
        copied("text/plain", said)
    }

    #[test]
    fn what_was_copied_last_is_given_again_once_its_program_is_gone() {
        let mut shelf = Shelf::with(Pinned::nowhere());

        assert!(shelf.hears(Heard::Gone, 5).is_none());

        for said in ["one", "two", "one"] {
            shelf.hears(Heard::of(News::Copied(text(said))), 5);
        }

        assert_eq!(shelf.hears(Heard::Gone, 5), Some(text("one")));
        assert_eq!(shelf.all().len(), 2);
    }

    #[test]
    fn what_is_not_to_be_kept_stays_away_once_it_is_gone() {
        let mut shelf = Shelf::with(Pinned::nowhere());

        shelf.hears(Heard::of(News::Copied(text("one"))), 5);
        shelf.hears(Heard::NotToBeKept, 5);

        assert!(shelf.hears(Heard::Gone, 5).is_none());
        assert!(shelf.last().is_none());
        assert_eq!(shelf.all().len(), 1);

        shelf.takes_out(&text("one"));

        assert_eq!(shelf.last(), Some(text("one")));
    }

    #[test]
    fn the_oldest_goes_first_and_the_last_stays_even_when_none_are_to_be_kept() {
        let mut shelf = Shelf::with(Pinned::nowhere());

        for said in ["one", "two", "three"] {
            shelf.hears(Heard::of(News::Copied(text(said))), 2);
        }

        let kept: Vec<_> = shelf.all().into_iter().map(|kept| kept.copied).collect();

        assert_eq!(kept, [text("three"), text("two")]);

        shelf.hears(Heard::of(News::Copied(text("four"))), 0);

        assert_eq!(shelf.all().len(), 1);
    }

    #[test]
    fn what_is_pinned_outlives_all_others_until_it_is_taken_away() {
        let mut shelf = Shelf::with(Pinned::nowhere());
        let said = |shelf: &Shelf| -> Vec<String> {
            shelf
                .all()
                .iter()
                .map(|kept| String::from_utf8(kept.copied.kinds[0].1.clone()).unwrap())
                .collect()
        };

        shelf.hears(Heard::of(News::Copied(text("pinned"))), 2);
        shelf.turn_the_pin(&text("pinned")).unwrap();

        for said in ["one", "two", "three"] {
            shelf.hears(Heard::of(News::Copied(text(said))), 2);
        }

        assert_eq!(said(&shelf), ["three", "two", "pinned"]);
        assert!(!shelf.takes_away(&text("two")).unwrap());
        assert!(shelf.takes_away(&text("three")).unwrap());
        assert_eq!(shelf.last(), None);

        shelf.hears(Heard::of(News::Copied(text("four"))), 2);
        shelf.clear();

        assert_eq!(said(&shelf), ["pinned"]);
        assert_eq!(shelf.last(), None);
    }

    #[test]
    fn it_is_told_in_a_line_what_was_copied() {
        let line = What::of(&text("\n  A line\nand another\n"));
        let files = What::of(&copied("text/uri-list", "file:///a/b%20c\r\nfile:///d\r\n"));

        assert!(matches!(line, What::Text { start, lines: 2 } if start == "  A line\nand another"));
        assert!(matches!(files, What::Files { first, others: 1, .. } if first == "b c"));
    }
}
