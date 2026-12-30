use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
};

use vde_core::{Picture, Pixels, Size};

use crate::folders::of_data;

const KINDS: [&str; 3] = ["svg", "png", "webp"];
const FALLBACK: &str = "hicolor";
const ON_DARK: &str = "breeze-dark";
const USUAL: [&str; 2] = ["breeze", "Adwaita"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fits {
    least: u32,
    most: u32,
}

#[derive(Debug, Default)]
struct Theme {
    known: HashMap<String, Vec<(Fits, PathBuf)>>,
}

#[derive(Debug, Default)]
pub struct Icons {
    is_on_dark: bool,
    themes: Vec<Theme>,
    drawn: HashMap<(String, u32), Option<Picture>>,
}

#[derive(Debug, Default)]
pub struct Shelf {
    kept: Option<(Option<String>, bool, Icons)>,
}

impl Shelf {
    pub fn icons(&mut self, theme: Option<&str>, is_on_dark: bool) -> &mut Icons {
        let kept = self
            .kept
            .take_if(|(known, is_dark, _)| known.as_deref() == theme && *is_dark == is_on_dark);
        let (_, _, icons) = self.kept.insert(kept.unwrap_or_else(|| {
            (
                theme.map(str::to_owned),
                is_on_dark,
                Icons::of(theme, is_on_dark),
            )
        }));

        icons
    }
}

impl Fits {
    const fn away_from(self, size: u32) -> u32 {
        if size < self.least {
            (self.least - size) * 2
        } else {
            size.saturating_sub(self.most) * 3
        }
    }
}

impl Icons {
    fn of(theme: Option<&str>, is_on_dark: bool) -> Self {
        let folders = folders_of_themes();
        let loose: Vec<PathBuf> = of_data()
            .into_iter()
            .map(|folder| folder.join("pixmaps"))
            .chain(folders.iter().cloned())
            .collect();

        Self::within(&folders, &loose, theme, is_on_dark)
    }

    fn within(
        folders: &[PathBuf],
        loose: &[PathBuf],
        chosen: Option<&str>,
        is_on_dark: bool,
    ) -> Self {
        let usual = is_on_dark
            .then_some(ON_DARK)
            .into_iter()
            .chain(USUAL)
            .chain([FALLBACK]);
        let mut names: Vec<String> = chosen.into_iter().map(str::to_owned).collect();
        let mut at = 0;

        while let Some(name) = names.get(at) {
            for from in taken_after(name, folders) {
                if from != FALLBACK && !names.contains(&from) {
                    names.push(from);
                }
            }

            at += 1;
        }

        for name in usual {
            if !names.iter().any(|known| known == name) {
                names.push(name.to_owned());
            }
        }

        let mut themes: Vec<Theme> = names
            .iter()
            .map(|name| Theme::named(name, folders))
            .collect();
        let mut beside = Theme::default();

        for folder in loose {
            beside.take_in(
                folder,
                Fits {
                    least: 48,
                    most: 48,
                },
            );
        }

        themes.push(beside);

        Self {
            themes,
            is_on_dark,
            drawn: HashMap::new(),
        }
    }

    pub fn find(&self, name: &str, size: u32) -> Option<PathBuf> {
        if name.starts_with('/') {
            return Some(PathBuf::from(name)).filter(|path| path.is_file());
        }

        let bare = bare(name);

        self.themes.iter().find_map(|theme| {
            theme
                .known
                .get(bare)?
                .iter()
                .min_by_key(|(fits, _)| fits.away_from(size))
                .map(|(_, path)| path.clone())
        })
    }

    pub fn drawn_from(&mut self, folder: Option<&Path>, name: &str, size: u32) -> Option<Picture> {
        let picture = folder
            .and_then(|folder| below(folder, bare(name), size))
            .and_then(|path| picture_of(&path, size))
            .or_else(|| self.drawn(name, size))?;

        Some(if bare(name).ends_with("-symbolic") {
            inked(&picture, self.is_on_dark)
        } else {
            picture
        })
    }

    pub fn drawn(&mut self, name: &str, size: u32) -> Option<Picture> {
        let key = (name.to_owned(), size);

        if let Some(known) = self.drawn.get(&key) {
            return known.clone();
        }

        let drawn = self
            .find(name, size)
            .and_then(|path| picture_of(&path, size));

        self.drawn.insert(key, drawn.clone());
        drawn
    }
}

impl Theme {
    fn named(name: &str, folders: &[PathBuf]) -> Self {
        let mut theme = Self::default();
        let roots: Vec<PathBuf> = folders
            .iter()
            .map(|folder| folder.join(name))
            .filter(|root| root.is_dir())
            .collect();
        let mut taken = HashSet::new();

        for described in &roots {
            let Ok(text) = fs::read_to_string(described.join("index.theme")) else {
                continue;
            };

            for (folder, fits) in folders_in(&text) {
                if taken.insert(folder.clone()) {
                    for root in &roots {
                        theme.take_in(&root.join(&folder), fits);
                    }
                }
            }
        }

        theme
    }

    fn take_in(&mut self, folder: &Path, fits: Fits) {
        let Ok(files) = fs::read_dir(folder) else {
            return;
        };

        for path in files.flatten().map(|file| file.path()) {
            let is_an_icon = path
                .extension()
                .is_some_and(|kind| KINDS.iter().any(|known| kind == *known));

            if let Some(name) = path.file_stem().filter(|_| is_an_icon) {
                let name = name.to_string_lossy().into_owned();

                self.known.entry(name).or_default().push((fits, path));
            }
        }
    }
}

fn bare(name: &str) -> &str {
    KINDS
        .iter()
        .find_map(|kind| name.strip_suffix(&format!(".{kind}")))
        .unwrap_or(name)
}

fn below(folder: &Path, name: &str, size: u32) -> Option<PathBuf> {
    const DEEPEST: usize = 5;

    let mut folders = vec![(folder.to_path_buf(), 0)];
    let mut found: Vec<(u32, PathBuf)> = Vec::new();

    while let Some((folder, deep)) = folders.pop() {
        for file in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = file.path();

            if file.file_type().is_ok_and(|kind| kind.is_dir()) {
                if deep < DEEPEST {
                    folders.push((path, deep + 1));
                }
            } else if path.file_stem().is_some_and(|stem| stem == name)
                && let Some(kind) = path.extension().and_then(|kind| kind.to_str())
                && KINDS.contains(&kind)
            {
                let is_drawn_anew = kind == "svg";
                let away = path
                    .iter()
                    .filter_map(|part| part.to_str()?.split('x').next()?.parse::<u32>().ok())
                    .next_back()
                    .map_or(size, |side| side.abs_diff(size));

                found.push((if is_drawn_anew { 0 } else { away + 1 }, path));
            }
        }
    }

    found.into_iter().min().map(|(_, path)| path)
}

fn inked(picture: &Picture, is_on_dark: bool) -> Picture {
    const LIGHT: u8 = 0xe6;
    const DARK: u8 = 0x2c;

    let ink = u16::from(if is_on_dark { LIGHT } else { DARK });

    Pixels {
        size: picture.size,
        bytes: picture
            .bytes
            .as_chunks()
            .0
            .iter()
            .flat_map(|&[.., alpha]: &[u8; 4]| {
                let laid = (ink * u16::from(alpha) / 255) as u8;

                [laid, laid, laid, alpha]
            })
            .collect(),
    }
    .into()
}

pub fn icon_of(name: &str, theme: Option<&str>, is_on_dark: bool, size: u32) -> Option<Picture> {
    Icons::of(theme, is_on_dark).drawn(name, size)
}

pub fn icon_themes() -> Vec<String> {
    let mut names: Vec<String> = folders_of_themes()
        .iter()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flat_map(|themes| themes.flatten())
        .filter(|theme| {
            fs::read_to_string(theme.path().join("index.theme")).is_ok_and(|text| {
                !folders_in(&text).is_empty() && said_of_the_theme(&text, "Hidden") != Some("true")
            })
        })
        .filter_map(|theme| theme.file_name().into_string().ok())
        .filter(|name| name != FALLBACK)
        .collect();

    names.sort_by_cached_key(|name| name.to_lowercase());
    names.dedup();
    names
}

pub fn pointer_themes() -> Vec<String> {
    let mut names: Vec<String> = folders_of_themes()
        .iter()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flat_map(|themes| themes.flatten())
        .filter(|theme| theme.path().join("cursors").is_dir())
        .filter_map(|theme| theme.file_name().into_string().ok())
        .collect();

    names.sort_by_cached_key(|name| name.to_lowercase());
    names.dedup();
    names
}

fn folders_of_themes() -> Vec<PathBuf> {
    env::home_dir()
        .map(|home| home.join(".icons"))
        .into_iter()
        .chain(of_data().into_iter().map(|folder| folder.join("icons")))
        .collect()
}

fn taken_after(theme: &str, folders: &[PathBuf]) -> Vec<String> {
    folders
        .iter()
        .find_map(|folder| fs::read_to_string(folder.join(theme).join("index.theme")).ok())
        .and_then(|text| said_of_the_theme(&text, "Inherits").map(str::to_owned))
        .unwrap_or_default()
        .split(',')
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

fn said_of_the_theme<'text>(text: &'text str, key: &str) -> Option<&'text str> {
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != "[Icon Theme]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(known, _)| known.trim_end() == key)
        .map(|(_, value)| value.trim_start())
}

pub(crate) fn picture_of(path: &Path, size: u32) -> Option<Picture> {
    let pixels = vde_picture::read(path, size).ok()?;
    let Size { width, height } = pixels.size;
    let longest = width.max(height);
    let side = i32::try_from(size).ok()?;

    if longest <= side {
        return Some(pixels.into());
    }

    let narrowed = |length: i32| (i64::from(length) * i64::from(side) / i64::from(longest)).max(1);
    let to = Size {
        width: i32::try_from(narrowed(width)).ok()?,
        height: i32::try_from(narrowed(height)).ok()?,
    };

    Some(vde_picture::scaled(&pixels, to).into())
}

fn folders_in(text: &str) -> Vec<(String, Fits)> {
    let mut folders = Vec::new();
    let mut lines = text.lines().map(str::trim).peekable();

    while let Some(line) = lines.next() {
        let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        else {
            continue;
        };
        let mut said = HashMap::new();

        while let Some(line) = lines.next_if(|line| !line.starts_with('[')) {
            if let Some((key, value)) = line.split_once('=') {
                said.insert(key.trim(), value.trim());
            }
        }

        let number = |key: &str| said.get(key).and_then(|value| value.parse::<u32>().ok());
        let Some(size) = number("Size") else {
            continue;
        };
        let scale = number("Scale").unwrap_or(1);

        let fits = match said.get("Type").copied() {
            Some("Scalable") => Fits {
                least: number("MinSize").unwrap_or(size) * scale,
                most: number("MaxSize").unwrap_or(size) * scale,
            },
            Some("Fixed") => Fits {
                least: size * scale,
                most: size * scale,
            },
            _ => {
                let around = number("Threshold").unwrap_or(2);

                Fits {
                    least: size.saturating_sub(around) * scale,
                    most: (size + around) * scale,
                }
            }
        };

        folders.push((name.to_owned(), fits));
    }

    folders
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process};

    use super::Icons;

    const SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">
        <rect width="1" height="1" fill="#00ff00"/></svg>"##;
    const INDEX: &str = "[Icon Theme]
Name=Hicolor

[16x16/apps]
Size=16
Type=Fixed

[48x48/apps]
Size=48

[scalable/apps]
Size=128
MinSize=8
MaxSize=512
Type=Scalable
";

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str, files: &[&str]) -> Self {
            let folder = env::temp_dir().join(format!("vde-icons-{name}-{}", process::id()));

            for file in files {
                let path = folder.join(file);

                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, SQUARE).unwrap();
            }

            fs::write(folder.join("hicolor/index.theme"), INDEX).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_icon_nearest_in_size_is_found_in_a_theme_and_else_beside_it() {
        let folder = Folder::new(
            "sizes",
            &[
                "hicolor/16x16/apps/sample.svg",
                "hicolor/48x48/apps/sample.svg",
                "hicolor/16x16/apps/other.svg",
                "hicolor/scalable/apps/other.svg",
                "loose/lone.svg",
            ],
        );
        let icons = Icons::within(
            std::slice::from_ref(&folder.0),
            &[folder.0.join("loose")],
            None,
            true,
        );
        let found = |name: &str, size: u32| {
            icons.find(name, size).map(|path| {
                path.strip_prefix(&folder.0)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
        };

        for (name, size, path) in [
            ("sample", 16, "hicolor/16x16/apps/sample.svg"),
            ("sample.png", 40, "hicolor/48x48/apps/sample.svg"),
            ("sample", 256, "hicolor/48x48/apps/sample.svg"),
            ("other", 48, "hicolor/scalable/apps/other.svg"),
            ("lone", 48, "loose/lone.svg"),
        ] {
            assert_eq!(found(name, size).as_deref(), Some(path), "{name} {size}");
        }

        assert_eq!(found("missing", 48), None);
        assert_eq!(icons.find("/no/such/icon.png", 48), None);
    }

    #[test]
    fn a_chosen_theme_comes_first_and_then_those_it_takes_after() {
        let folder = Folder::new(
            "chosen",
            &[
                "hicolor/scalable/apps/one.svg",
                "hicolor/scalable/apps/two.svg",
                "hicolor/scalable/apps/three.svg",
                "Fine/scalable/apps/one.svg",
                "Finer/scalable/apps/two.svg",
            ],
        );
        let others = INDEX.split_once("\n\n").unwrap().1;

        for (name, after) in [("Fine", "Finer,hicolor"), ("Finer", "Fine")] {
            fs::write(
                folder.0.join(name).join("index.theme"),
                format!("[Icon Theme]\nName={name}\nInherits={after}\n\n{others}"),
            )
            .unwrap();
        }

        let icons = Icons::within(std::slice::from_ref(&folder.0), &[], Some("Fine"), false);

        for (name, theme) in [("one", "Fine"), ("two", "Finer"), ("three", "hicolor")] {
            let path = icons.find(name, 48).unwrap();

            assert!(path.starts_with(folder.0.join(theme)), "{}", path.display());
        }
    }

    #[test]
    fn an_icon_is_drawn_once_and_as_large_as_it_is_asked_for() {
        let folder = Folder::new("drawn", &["hicolor/scalable/apps/sample.svg"]);
        let mut icons = Icons::within(std::slice::from_ref(&folder.0), &[], None, false);

        let drawn = icons.drawn("sample", 24).unwrap();

        assert_eq!((drawn.size.width, drawn.size.height), (24, 24));
        assert_eq!(drawn.bytes[..4], [0, 255, 0, 255]);
        assert_eq!(icons.drawn("sample", 24), Some(drawn));
        assert_eq!(icons.drawn("missing", 24), None);
    }
}
