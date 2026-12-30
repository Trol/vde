use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub fn said(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

pub fn of_data() -> Vec<PathBuf> {
    let own = said("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".local/share")));
    let shared = said("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());

    each_once(own.into_iter().chain(env::split_paths(&shared)))
}

fn each_once(folders: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut once: Vec<PathBuf> = Vec::new();

    for folder in folders {
        if !once.contains(&folder) {
            once.push(folder);
        }
    }

    once
}

pub fn own_folder(key: &str, usual: &str) -> Option<PathBuf> {
    let home = env::home_dir()?;

    Some(own_folder_said_in(&own_folders(), &home, key, usual))
}

pub fn own_folders() -> String {
    said("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".config")))
        .and_then(|folder| fs::read_to_string(folder.join("user-dirs.dirs")).ok())
        .unwrap_or_default()
}

pub fn own_folder_said_in(said: &str, home: &Path, key: &str, usual: &str) -> PathBuf {
    said.lines()
        .filter_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
        .map(|path| path.trim_matches('"'))
        .map(|path| match path.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(path),
        })
        .next_back()
        .unwrap_or_else(|| home.join(usual))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::each_once;

    #[test]
    fn a_folder_named_twice_is_read_once_and_where_it_stood_first() {
        let folders = ["/usr/share", "/usr/local/share", "/usr/share"].map(PathBuf::from);

        assert_eq!(
            each_once(folders),
            ["/usr/share", "/usr/local/share"].map(PathBuf::from)
        );
    }
}
