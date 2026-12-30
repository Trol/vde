use std::{env, path::PathBuf};

pub fn said(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

pub fn of_data() -> Vec<PathBuf> {
    let own = said("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".local/share")));
    let shared = said("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());

    own.into_iter().chain(env::split_paths(&shared)).collect()
}
