use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use crate::folders::of_data;

const USUAL: &str = "freedesktop";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundTheme {
    pub id: String,
    pub name: String,
}

impl SoundTheme {
    pub fn is_the_usual(&self) -> bool {
        self.id == USUAL
    }
}

pub fn sound_themes() -> Vec<SoundTheme> {
    themes_in(&of_data())
}

fn themes_in(folders: &[PathBuf]) -> Vec<SoundTheme> {
    let mut found = BTreeMap::new();

    for theme in folders
        .iter()
        .filter_map(|folder| fs::read_dir(folder.join("sounds")).ok())
        .flat_map(|themes| themes.flatten())
    {
        let Ok(id) = theme.file_name().into_string() else {
            continue;
        };

        if let Some(name) = name_of(&theme.path()) {
            found.entry(id).or_insert(name);
        }
    }

    let mut themes: Vec<SoundTheme> = found
        .into_iter()
        .map(|(id, name)| SoundTheme { id, name })
        .collect();

    themes.sort_by_cached_key(|theme| (!theme.is_the_usual(), theme.name.to_lowercase()));
    themes
}

fn name_of(theme: &Path) -> Option<String> {
    let text = fs::read_to_string(theme.join("index.theme")).ok()?;
    let said = |key: &str| {
        text.lines()
            .filter_map(|line| line.split_once('='))
            .find(|(known, _)| known.trim() == key)
            .map(|(_, value)| value.trim().to_owned())
    };

    if said("Hidden").is_some_and(|hidden| hidden == "true") {
        return None;
    }

    said("Name").filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::{SoundTheme, themes_in};

    #[test]
    fn sound_themes_are_found_once_by_name_with_the_usual_one_first() {
        let folder = env::temp_dir().join(format!("vde-sound-themes-{}", process::id()));

        for (path, text) in [
            (
                "own/sounds/waves",
                "[Sound Theme]\nName=My waves\nName[de]=Wellen\n",
            ),
            ("shared/sounds/waves", "[Sound Theme]\nName=Waves\n"),
            ("shared/sounds/freedesktop", "[Sound Theme]\nName=Usual\n"),
            ("shared/sounds/ants", "[Sound Theme]\nName=ants\n"),
            (
                "shared/sounds/secret",
                "[Sound Theme]\nName=Secret\nHidden=true\n",
            ),
        ] {
            let theme = folder.join(path);

            fs::create_dir_all(&theme).unwrap();
            fs::write(theme.join("index.theme"), text).unwrap();
        }

        fs::create_dir_all(folder.join("shared/sounds/no-theme")).unwrap();

        let themes = themes_in(&["own", "shared"].map(|name| folder.join(name)));
        let theme = |id: &str, name: &str| SoundTheme {
            id: id.to_owned(),
            name: name.to_owned(),
        };

        assert_eq!(
            themes,
            [
                theme("freedesktop", "Usual"),
                theme("ants", "ants"),
                theme("waves", "My waves"),
            ]
        );

        fs::remove_dir_all(folder).unwrap();
    }
}
