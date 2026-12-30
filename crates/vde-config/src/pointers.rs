use std::{
    env, fs,
    path::{Path, PathBuf},
};

use crate::Pointer;

impl Pointer {
    pub const OWN: &str = "VDE";

    pub fn worn(&self) -> String {
        self.theme.clone().unwrap_or_else(Self::usual)
    }

    pub fn usual() -> String {
        usual_among(&folders(), said("XCURSOR_THEME"))
    }
}

fn usual_among(folders: &[PathBuf], said: Option<String>) -> String {
    const OF_THE_SYSTEM: &str = "default";

    let is_there = folders
        .iter()
        .any(|folder| folder.join(Pointer::OWN).join("cursors").is_dir());

    if is_there {
        return Pointer::OWN.to_owned();
    }

    said.or_else(|| taken_after(folders, OF_THE_SYSTEM))
        .unwrap_or_else(|| OF_THE_SYSTEM.to_owned())
}

fn taken_after(folders: &[PathBuf], theme: &str) -> Option<String> {
    let described = folders
        .iter()
        .find_map(|folder| fs::read_to_string(folder.join(theme).join("index.theme")).ok())?;
    let (_, names) = described
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == "Inherits")?;

    names
        .split(',')
        .map(str::trim)
        .find(|name| !name.is_empty())
        .map(str::to_owned)
}

fn folders() -> Vec<PathBuf> {
    let split = |said: String| env::split_paths(&said).collect::<Vec<_>>();

    if let Some(said) = said("XCURSOR_PATH") {
        return split(said);
    }

    let home = env::home_dir().unwrap_or_default();
    let data = said("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from);
    let of_all = said("XDG_DATA_DIRS").map_or_else(
        || ["/usr/local/share", "/usr/share"].map(PathBuf::from).into(),
        split,
    );

    [data.join("icons"), home.join(".icons")]
        .into_iter()
        .chain(of_all.iter().map(|folder| folder.join("icons")))
        .filter(|folder| folder.is_absolute() && folder != Path::new("/"))
        .collect()
}

fn said(name: &str) -> Option<String> {
    env::var(name).ok().filter(|said| !said.is_empty())
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::usual_among;

    #[test]
    fn the_own_pointers_are_worn_where_they_are_and_those_of_the_system_where_not() {
        let folder = env::temp_dir().join(format!("vde-pointers-{}", process::id()));
        let folders = [folder.clone()];

        fs::create_dir_all(folder.join("default")).unwrap();
        fs::write(
            folder.join("default/index.theme"),
            "[Icon Theme]\nInherits=Fine, Other\n",
        )
        .unwrap();

        assert_eq!(usual_among(&folders, None), "Fine");
        assert_eq!(usual_among(&folders, Some("Said".to_owned())), "Said");
        assert_eq!(usual_among(&[], None), "default");

        fs::create_dir_all(folder.join("VDE/cursors")).unwrap();

        assert_eq!(usual_among(&folders, Some("Said".to_owned())), "VDE");

        fs::remove_dir_all(folder).unwrap();
    }
}
