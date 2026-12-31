use std::path::{Path, PathBuf};

use vde_programs::Mimes;
use vde_toolkit::config;
use vde_work::{Folder, Orders, Sorting};

use crate::error::{Error, Result};

const LOOKED_AT: [&str; 6] = [
    "image/png",
    "image/apng",
    "image/jpeg",
    "image/webp",
    "image/gif",
    "image/svg+xml",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub path: PathBuf,
    pub changed: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beside {
    pub own: Option<Sorting>,
    pub all: Vec<Listed>,
}

#[derive(Clone, Debug, Default)]
pub struct Order {
    pub general: config::Files,
    pub of_folders: Orders,
}

impl Order {
    pub fn of_the_person(general: config::Files) -> Self {
        Self {
            general,
            of_folders: Orders::of_the_person(),
        }
    }
}

pub fn pictures_in(folder: &Path, order: &Order, mimes: &Mimes) -> Result<Vec<Listed>> {
    let folder = Folder::read(folder.to_path_buf(), mimes)?;
    let by = order.of_folders.by_for(&order.general, &folder.path);

    Ok(folder
        .order(&by, "")
        .into_iter()
        .map(|at| &folder.entries[at])
        .filter(|entry| LOOKED_AT.contains(&entry.kind.as_str()))
        .map(|entry| Listed {
            path: folder.path.join(&entry.name),
            changed: entry.changed,
        })
        .collect())
}

pub fn pictures_beside(picture: &Path, order: &Order, mimes: &Mimes) -> Result<Beside> {
    let mut all = match picture.parent() {
        Some(folder) => pictures_in(folder, order, mimes)?,
        None => Vec::new(),
    };

    if !all.iter().any(|listed| listed.path == picture) {
        all.insert(
            0,
            Listed {
                path: picture.to_path_buf(),
                changed: 0,
            },
        );
    }

    Ok(Beside {
        own: picture
            .parent()
            .and_then(|folder| order.of_folders.of(folder)),
        all,
    })
}

pub fn first_in(folder: &Path, order: &Order, mimes: &Mimes) -> Result<PathBuf> {
    pictures_in(folder, order, mimes)?
        .into_iter()
        .next()
        .map(|listed| listed.path)
        .ok_or_else(|| Error::NoneThere {
            folder: folder.to_path_buf(),
        })
}

pub fn first_of_the_dropped(
    paths: &[PathBuf],
    order: &Order,
    mimes: &Mimes,
) -> Result<Option<PathBuf>> {
    let is_a_picture = |path: &&PathBuf| LOOKED_AT.contains(&mimes.of_a_file(path).as_str());

    if let Some(picture) = paths.iter().find(is_a_picture) {
        return Ok(Some(picture.clone()));
    }

    match paths.first() {
        Some(folder) if folder.is_dir() => first_in(folder, order, mimes).map(Some),
        Some(path) => Err(Error::NotAPicture { path: path.clone() }),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use vde_programs::Mimes;
    use vde_toolkit::config::{self, Sorted};
    use vde_work::{Orders, Sorting};

    use super::{Listed, Order, first_in, first_of_the_dropped, pictures_beside, pictures_in};
    use crate::{error::Error, scratch::Scratch};

    #[test]
    fn of_what_is_dropped_the_first_picture_is_shown_or_the_first_in_a_folder() {
        let scratch = Scratch::new("dropped");
        let (order, mimes) = (Order::default(), Mimes::load());
        let folder = scratch.at("");
        let there = |name: &str| scratch.at(name);

        fs::write(there("words.txt"), "words").unwrap();
        fs::write(there("b.png"), "").unwrap();
        fs::write(there("a.png"), "").unwrap();

        let shown = |paths: &[PathBuf]| first_of_the_dropped(paths, &order, &mimes);

        assert_eq!(
            shown(&[there("words.txt"), there("b.png")]).unwrap(),
            Some(there("b.png"))
        );
        assert_eq!(shown(&[folder]).unwrap(), Some(there("a.png")));
        assert_eq!(shown(&[]).unwrap(), None);
        assert!(matches!(
            shown(&[there("words.txt")]),
            Err(Error::NotAPicture { path }) if path == there("words.txt")
        ));
    }

    #[test]
    fn only_pictures_are_gone_through_and_in_the_order_of_the_files() {
        let scratch = Scratch::new("folder");

        for name in ["10.png", "2.jpg", "notes.txt", ".hidden.png", "a.svg"] {
            fs::write(scratch.at(name), "").unwrap();
        }

        let (order, mimes) = (Order::default(), Mimes::load());

        assert_eq!(
            named(pictures_in(&scratch.at(""), &order, &mimes).unwrap()),
            ["2.jpg", "10.png", "a.svg"]
        );
        assert_eq!(
            named(
                pictures_beside(&scratch.at(".hidden.png"), &order, &mimes)
                    .unwrap()
                    .all
            ),
            [".hidden.png", "2.jpg", "10.png", "a.svg"]
        );
    }

    #[test]
    fn a_folder_with_an_order_of_its_own_is_gone_through_in_it() {
        let scratch = Scratch::new("own-order");

        for (name, holds) in [("a.png", "a"), ("b.png", "bbb"), ("c.png", "cc")] {
            fs::write(scratch.at(name), holds).unwrap();
        }

        let mimes = Mimes::load();
        let largest_first = Sorting {
            sorted: Sorted::Size,
            is_falling: true,
        };
        let general = config::Files {
            is_falling: true,
            ..config::Files::default()
        };
        let mut of_folders = Orders::default();

        let by_the_general_one = Order {
            general,
            of_folders: of_folders.clone(),
        };

        of_folders.keep(&scratch.at(""), largest_first);

        let by_its_own = Order {
            of_folders,
            ..by_the_general_one.clone()
        };

        assert_eq!(
            named(pictures_in(&scratch.at(""), &by_the_general_one, &mimes).unwrap()),
            ["c.png", "b.png", "a.png"]
        );

        let beside = pictures_beside(&scratch.at("c.png"), &by_its_own, &mimes).unwrap();

        assert_eq!(named(beside.all), ["b.png", "c.png", "a.png"]);
        assert_eq!(beside.own, Some(largest_first));
        assert_eq!(
            first_in(&scratch.at(""), &by_its_own, &mimes).unwrap(),
            scratch.at("b.png")
        );
    }

    fn named(all: Vec<Listed>) -> Vec<String> {
        all.iter()
            .map(|listed| {
                listed
                    .path
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn a_folder_without_pictures_says_so() {
        let scratch = Scratch::new("no-pictures");

        assert!(matches!(
            first_in(&scratch.at(""), &Order::default(), &Mimes::load()),
            Err(Error::NoneThere { .. })
        ));
    }
}
