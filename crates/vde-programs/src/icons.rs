use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
};

use vde_core::{Picture, Size};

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
    themes: Vec<Theme>,
    drawn: HashMap<(String, u32), Option<Picture>>,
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
    pub fn here(is_on_dark: bool) -> Self {
        let folders: Vec<PathBuf> = env::home_dir()
            .map(|home| home.join(".icons"))
            .into_iter()
            .chain(of_data().into_iter().map(|folder| folder.join("icons")))
            .collect();
        let loose: Vec<PathBuf> = of_data()
            .into_iter()
            .map(|folder| folder.join("pixmaps"))
            .chain(folders.iter().cloned())
            .collect();

        Self::within(&folders, &loose, is_on_dark)
    }

    fn within(folders: &[PathBuf], loose: &[PathBuf], is_on_dark: bool) -> Self {
        let mut themes: Vec<Theme> = is_on_dark
            .then_some(ON_DARK)
            .into_iter()
            .chain(USUAL)
            .chain([FALLBACK])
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
            drawn: HashMap::new(),
        }
    }

    pub fn find(&self, name: &str, size: u32) -> Option<PathBuf> {
        if name.starts_with('/') {
            return Some(PathBuf::from(name)).filter(|path| path.is_file());
        }

        let bare = KINDS
            .iter()
            .find_map(|kind| name.strip_suffix(&format!(".{kind}")))
            .unwrap_or(name);

        self.themes.iter().find_map(|theme| {
            theme
                .known
                .get(bare)?
                .iter()
                .min_by_key(|(fits, _)| fits.away_from(size))
                .map(|(_, path)| path.clone())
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
    fn an_icon_is_drawn_once_and_as_large_as_it_is_asked_for() {
        let folder = Folder::new("drawn", &["hicolor/scalable/apps/sample.svg"]);
        let mut icons = Icons::within(std::slice::from_ref(&folder.0), &[], false);

        let drawn = icons.drawn("sample", 24).unwrap();

        assert_eq!((drawn.size.width, drawn.size.height), (24, 24));
        assert_eq!(drawn.bytes[..4], [0, 255, 0, 255]);
        assert_eq!(icons.drawn("sample", 24), Some(drawn));
        assert_eq!(icons.drawn("missing", 24), None);
    }
}
