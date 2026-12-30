use std::{collections::VecDeque, sync::Arc};

use vde_core::{Picture, Pixels, Size, path_of};
use vde_toolkit::wayland::{Copied, News};

const PLAIN: [&str; 4] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
];
const FILES: &str = "text/uri-list";

#[derive(Clone, Debug)]
pub struct Kept {
    pub copied: Arc<Copied>,
    pub what: What,
}

#[derive(Clone, Debug)]
pub enum What {
    Text {
        line: String,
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

#[derive(Debug, Default)]
pub struct Shelf {
    latest_first: VecDeque<Kept>,
    is_kept_as_it_is: bool,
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
                    seen: seen_in(copied).map(|(seen, _)| seen),
                };
            }
        }

        let text = PLAIN
            .into_iter()
            .find_map(|kind| copied.of(kind))
            .map(String::from_utf8_lossy)
            .filter(|text| !text.trim().is_empty());

        if let Some(text) = text {
            const LONGEST: usize = 200;

            let line = text.trim_start().lines().next().unwrap_or_default();

            return Self::Text {
                line: line.chars().take(LONGEST).collect(),
                lines: text.trim_end().lines().count(),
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
    pub fn hears(&mut self, news: News, most: usize) -> Option<Arc<Copied>> {
        match news {
            News::NotToBeKept => {
                self.is_kept_as_it_is = true;
                None
            }

            News::Copied(copied) => {
                self.is_kept_as_it_is = false;
                self.put(copied);
                self.holds_at_most(most);
                None
            }

            News::Gone if self.is_kept_as_it_is => None,
            News::Gone => self.last(),
        }
    }

    pub fn last(&self) -> Option<Arc<Copied>> {
        self.latest_first
            .front()
            .filter(|_| !self.is_kept_as_it_is)
            .map(|kept| Arc::clone(&kept.copied))
    }

    fn put(&mut self, copied: Arc<Copied>) {
        let known = self
            .latest_first
            .iter()
            .position(|kept| kept.copied == copied)
            .and_then(|at| self.latest_first.remove(at));

        self.latest_first.push_front(known.unwrap_or_else(|| Kept {
            what: What::of(&copied),
            copied,
        }));
    }

    pub fn holds_at_most(&mut self, count: usize) {
        const MOST_BYTES: usize = 128 << 20;

        self.latest_first.truncate(count.max(1));

        while self.latest_first.len() > 1
            && self
                .latest_first
                .iter()
                .map(|kept| kept.copied.size())
                .sum::<usize>()
                > MOST_BYTES
        {
            self.latest_first.pop_back();
        }
    }

    pub fn takes_out(&mut self, copied: &Arc<Copied>) {
        self.is_kept_as_it_is = false;
        self.put(Arc::clone(copied));
    }

    pub fn forget(&mut self) {
        self.latest_first.truncate(1);
    }

    pub fn all(&self) -> Vec<Kept> {
        self.latest_first.iter().cloned().collect()
    }
}

fn seen_in(copied: &Copied) -> Option<(Picture, Size)> {
    const SIDE: u32 = 96;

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

    use super::{Shelf, What};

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
        let mut shelf = Shelf::default();

        assert!(shelf.hears(News::Gone, 5).is_none());

        for said in ["one", "two", "one"] {
            shelf.hears(News::Copied(text(said)), 5);
        }

        assert_eq!(shelf.hears(News::Gone, 5), Some(text("one")));
        assert_eq!(shelf.all().len(), 2);
    }

    #[test]
    fn what_is_not_to_be_kept_stays_away_once_it_is_gone() {
        let mut shelf = Shelf::default();

        shelf.hears(News::Copied(text("one")), 5);
        shelf.hears(News::NotToBeKept, 5);

        assert!(shelf.hears(News::Gone, 5).is_none());
        assert!(shelf.last().is_none());
        assert_eq!(shelf.all().len(), 1);

        shelf.takes_out(&text("one"));

        assert_eq!(shelf.last(), Some(text("one")));
    }

    #[test]
    fn the_oldest_goes_first_and_the_last_stays_even_when_none_are_to_be_kept() {
        let mut shelf = Shelf::default();

        for said in ["one", "two", "three"] {
            shelf.hears(News::Copied(text(said)), 2);
        }

        let kept: Vec<_> = shelf.all().into_iter().map(|kept| kept.copied).collect();

        assert_eq!(kept, [text("three"), text("two")]);

        shelf.hears(News::Copied(text("four")), 0);

        assert_eq!(shelf.all().len(), 1);
    }

    #[test]
    fn it_is_told_in_a_line_what_was_copied() {
        let line = What::of(&text("\n  A line\nand another\n"));
        let files = What::of(&copied("text/uri-list", "file:///a/b%20c\r\nfile:///d\r\n"));

        assert!(matches!(line, What::Text { line, lines: 3 } if line == "A line"));
        assert!(matches!(files, What::Files { first, others: 1, .. } if first == "b c"));
    }
}
