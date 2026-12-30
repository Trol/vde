use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use vde_programs::Mimes;
use vde_toolkit::{Chosen, Pick, config};
use vde_work::{Entry, Folder, title_of};

use crate::choosing::Only;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Onward,
    Back,
    Forward,
    Again,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub path: PathBuf,
    pub number: u64,
    step: Step,
    chooses: Vec<OsString>,
}

#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub folder: Rc<Folder>,
    pub order: Rc<Vec<usize>>,
    pub chosen: Rc<Chosen>,
}

#[derive(Debug)]
pub struct Seen {
    pub listing: Listing,
    pub sought: Option<String>,
    pub asked: Option<Asked>,
    pub only: Option<Rc<Only>>,
    before: Vec<PathBuf>,
    after: Vec<PathBuf>,
    letters: String,
    lettered_at: Option<Instant>,
}

impl Listing {
    pub fn entry(&self, place: usize) -> Option<&Entry> {
        self.folder.entries.get(*self.order.get(place)?)
    }

    pub fn chosen_entries(&self) -> impl Iterator<Item = &Entry> {
        self.chosen.items().filter_map(|place| self.entry(place))
    }

    pub fn chosen_paths(&self) -> Vec<PathBuf> {
        self.chosen_entries()
            .map(|entry| self.folder.path.join(&entry.name))
            .collect()
    }

    pub fn kind_of(&self, path: &Path, mimes: &Mimes) -> String {
        let name = path.file_name();

        self.folder
            .entries
            .iter()
            .filter(|_| path.parent() == Some(&self.folder.path))
            .find(|entry| Some(entry.name.as_os_str()) == name)
            .map_or_else(|| mimes.of_a_file(path), |entry| entry.kind.clone())
    }

    fn named(&self) -> Vec<OsString> {
        (0..self.order.len())
            .filter_map(|place| Some(self.entry(place)?.name.clone()))
            .collect()
    }
}

impl Seen {
    pub fn at(path: PathBuf) -> Self {
        Self {
            listing: Listing {
                folder: Rc::new(Folder {
                    path,
                    ..Folder::default()
                }),
                ..Listing::default()
            },
            sought: None,
            asked: None,
            only: None,
            before: Vec::new(),
            after: Vec::new(),
            letters: String::new(),
            lettered_at: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.listing.folder.path
    }

    pub fn can_go(&self, step: Step) -> bool {
        match step {
            Step::Back => !self.before.is_empty(),
            Step::Forward => !self.after.is_empty(),
            Step::Onward | Step::Again => true,
        }
    }

    pub fn ask(&mut self, path: PathBuf, step: Step, number: u64) {
        let chooses = self
            .path()
            .strip_prefix(&path)
            .ok()
            .and_then(|below| below.iter().next())
            .map(OsStr::to_owned)
            .into_iter()
            .collect();

        self.asked = Some(Asked {
            path,
            number,
            step,
            chooses,
        });
    }

    pub fn step(&mut self, step: Step, number: u64) -> bool {
        let to = match step {
            Step::Back => self.before.last().cloned(),
            Step::Forward => self.after.last().cloned(),
            Step::Onward => None,
            Step::Again => Some(self.listing.folder.path.clone()),
        };

        to.is_some_and(|path| {
            self.ask(path, step, number);
            true
        })
    }

    pub fn choose_once_read(&mut self, names: Vec<OsString>) {
        if let Some(asked) = &mut self.asked {
            asked.chooses = names;
        }
    }

    pub fn take(&mut self, folder: Folder, by: &config::Files) {
        let Some(asked) = self.asked.take() else {
            return;
        };
        let left = self.listing.folder.path.clone();
        let is_another = left != folder.path;

        match asked.step {
            Step::Again => {}

            Step::Onward if is_another => {
                self.before.push(left);
                self.after.clear();
            }

            Step::Onward => {}

            Step::Back => {
                self.before.pop();
                self.after.push(left);
            }

            Step::Forward => {
                self.after.pop();
                self.before.push(left);
            }
        }

        if is_another {
            self.sought = None;
            self.listing = Listing {
                folder: Rc::new(folder),
                ..Listing::default()
            };
            self.arrange(by);
        } else {
            let names = self.listing.named();

            self.listing.folder = Rc::new(folder);
            self.arrange_keeping(&names, by);
        }

        self.choose(&asked.chooses);
    }

    pub fn choose(&mut self, names: &[OsString]) {
        let places: Vec<usize> = (0..self.listing.order.len())
            .filter(|place| {
                self.listing
                    .entry(*place)
                    .is_some_and(|entry| names.contains(&entry.name))
            })
            .collect();

        if !places.is_empty() {
            self.listing.chosen = Rc::new(Chosen::these(places));
        }
    }

    pub fn arrange(&mut self, by: &config::Files) {
        let names = self.listing.named();

        self.arrange_keeping(&names, by);
    }

    fn arrange_keeping(&mut self, names: &[OsString], by: &config::Files) {
        let mut order = self
            .listing
            .folder
            .order(by, self.sought.as_deref().unwrap_or_default());

        if let Some(only) = &self.only {
            order.retain(|at| only.takes(&self.listing.folder.entries[*at]));
        }

        let places: HashMap<&OsStr, usize> = if self.listing.chosen.stands_at().is_none() {
            HashMap::new()
        } else {
            order
                .iter()
                .enumerate()
                .map(|(place, at)| (self.listing.folder.entries[*at].name.as_os_str(), place))
                .collect()
        };
        let chosen = self
            .listing
            .chosen
            .moved(|place| places.get(names.get(place)?.as_os_str()).copied());

        self.listing.chosen = Rc::new(chosen);
        self.listing.order = Rc::new(order);
    }

    pub fn keep_only(&mut self, place: Option<usize>) {
        self.listing.chosen = Rc::new(place.map_or_else(Chosen::default, Chosen::only));
    }

    pub fn pick(&mut self, pick: &Pick, now: Instant) {
        let count = self.listing.order.len();
        let pick = match pick {
            Pick::Letter(letter) => match self.found_by(*letter, now) {
                Some(place) => Pick::Only(place),
                None => return,
            },
            pick => pick.clone(),
        };

        Rc::make_mut(&mut self.listing.chosen).take(&pick, count);
    }

    fn found_by(&mut self, letter: char, now: Instant) -> Option<usize> {
        const TOGETHER: Duration = Duration::from_millis(900);

        let is_going_on = self
            .lettered_at
            .is_some_and(|at| now.saturating_duration_since(at) < TOGETHER);

        if !is_going_on {
            self.letters.clear();
        }

        self.lettered_at = Some(now);
        self.letters.extend(letter.to_lowercase());

        let count = self.listing.order.len();
        let is_one_again = {
            let mut letters = self.letters.chars();

            let first = letters.next();

            letters.clone().next().is_some() && letters.all(|letter| Some(letter) == first)
        };
        let sought: String = if is_one_again {
            self.letters.chars().take(1).collect()
        } else {
            self.letters.clone()
        };
        let stands_at = self.listing.chosen.stands_at().unwrap_or_default();

        let from = if is_going_on && !is_one_again {
            stands_at
        } else {
            stands_at + usize::from(self.listing.chosen.stands_at().is_some())
        };

        (0..count)
            .map(|place| (from + place) % count)
            .find(|place| {
                self.listing
                    .entry(*place)
                    .is_some_and(|entry| entry.shown.to_lowercase().starts_with(&sought))
            })
    }

    pub fn title(&self) -> String {
        title_of(self.path())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };

    use vde_programs::Mimes;
    use vde_toolkit::{Pick, config::Files};
    use vde_work::{Entry, Folder};

    use super::{Seen, Step};

    fn folder(path: &str, names: &[&str]) -> Folder {
        Folder {
            path: PathBuf::from(path),
            entries: names
                .iter()
                .map(|name| Entry::new(name.into(), None, false, &Mimes::default()))
                .collect(),
            ..Folder::default()
        }
    }

    fn go(seen: &mut Seen, path: &str, names: &[&str]) {
        seen.ask(PathBuf::from(path), Step::Onward, 0);
        seen.take(folder(path, names), &Files::default());
    }

    fn chosen(seen: &Seen) -> Vec<PathBuf> {
        seen.listing.chosen_paths()
    }

    #[test]
    fn one_goes_back_and_forward_and_finds_where_one_came_from() {
        let mut seen = Seen::at(PathBuf::from("/a/b/c"));

        go(&mut seen, "/a", &["b", "x"]);

        assert_eq!(chosen(&seen), [PathBuf::from("/a/b")]);

        go(&mut seen, "/other", &[]);

        assert!(seen.step(Step::Back, 1));

        seen.take(folder("/a", &["b"]), &Files::default());

        assert!(seen.can_go(Step::Back));
        assert!(seen.can_go(Step::Forward));

        go(&mut seen, "/third", &[]);

        assert!(!seen.can_go(Step::Forward));
    }

    #[test]
    fn what_is_chosen_stays_chosen_when_the_folder_changes() {
        let mut seen = Seen::at(PathBuf::from("/"));

        go(&mut seen, "/a", &["b", "c", "d"]);
        seen.pick(&Pick::Only(1), Instant::now());

        assert!(seen.step(Step::Again, 1));

        seen.take(folder("/a", &["a", "b", "c"]), &Files::default());

        assert_eq!(chosen(&seen), [PathBuf::from("/a/c")]);
    }

    #[test]
    fn letters_typed_together_find_a_name_and_one_again_the_next() {
        let mut seen = Seen::at(PathBuf::from("/"));
        let began = Instant::now();
        let later = began + Duration::from_secs(5);

        go(&mut seen, "/a", &["bar", "baz", "boo", "car"]);

        let mut after = |letter, at| {
            seen.pick(&Pick::Letter(letter), at);
            seen.listing.chosen.stands_at()
        };

        assert_eq!(after('b', began), Some(0));
        assert_eq!(after('o', began), Some(2));
        assert_eq!(after('c', later), Some(3));
        assert_eq!(after('b', later + Duration::from_secs(5)), Some(0));
    }
}
