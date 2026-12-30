use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    io,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
};

use zbus::interface;

pub const MANAGER: &str = "org.freedesktop.FileManager1";
pub const MANAGER_AT: &str = "/org/freedesktop/FileManager1";

pub struct FileManager;

#[interface(name = "org.freedesktop.FileManager1")]
impl FileManager {
    fn show_folders(&self, uris: Vec<String>, startup_id: String) {
        opened(
            paths_of(&uris).into_iter().map(|path| vec![path.into()]),
            &startup_id,
        );
    }

    fn show_items(&self, uris: Vec<String>, startup_id: String) {
        opened(beside_one_another("--show", paths_of(&uris)), &startup_id);
    }

    fn show_item_properties(&self, uris: Vec<String>, startup_id: String) {
        opened(beside_one_another("--about", paths_of(&uris)), &startup_id);
    }
}

fn paths_of(uris: &[String]) -> Vec<PathBuf> {
    uris.iter()
        .filter_map(|uri| vde_core::path_of(uri))
        .collect()
}

fn beside_one_another(
    asked: &'static str,
    paths: Vec<PathBuf>,
) -> impl Iterator<Item = Vec<OsString>> {
    let mut folders: BTreeMap<Option<PathBuf>, Vec<PathBuf>> = BTreeMap::new();

    for path in paths {
        folders
            .entry(path.parent().map(Into::into))
            .or_default()
            .push(path);
    }

    folders.into_values().map(move |paths| {
        [asked.into()]
            .into_iter()
            .chain(paths.into_iter().map(Into::into))
            .collect()
    })
}

fn opened(windows: impl Iterator<Item = Vec<OsString>>, startup_id: &str) {
    const MOST: usize = 8;

    for arguments in windows.take(MOST) {
        if let Err(error) = open(arguments, startup_id) {
            eprintln!("vde-portal: no folder could be opened: {error}");
        }
    }
}

fn open(arguments: Vec<OsString>, startup_id: &str) -> io::Result<()> {
    let program = env::current_exe()?.with_file_name("vde-files");
    let mut child = Command::new(program)
        .args(arguments)
        .envs((!startup_id.is_empty()).then_some(("XDG_ACTIVATION_TOKEN", startup_id)))
        .stdin(Stdio::null())
        .spawn()?;

    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{beside_one_another, paths_of};

    #[test]
    fn files_of_one_folder_are_shown_in_one_window() {
        let uris = [
            "file:///srv/a%20b",
            "file:///tmp/one",
            "https://example.org/",
            "file:///srv/c",
        ]
        .map(str::to_owned);
        let windows: Vec<Vec<String>> = beside_one_another("--show", paths_of(&uris))
            .map(|words| {
                words
                    .into_iter()
                    .map(|word| word.into_string().unwrap())
                    .collect()
            })
            .collect();

        assert_eq!(
            windows,
            [
                vec!["--show", "/srv/a b", "/srv/c"],
                vec!["--show", "/tmp/one"]
            ]
        );
    }
}
