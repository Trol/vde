use std::{path::PathBuf, process, sync::Arc};

use vde_core::address_of;

pub(crate) const FILES: &str = "text/uri-list";
pub(crate) const FILES_AND_WHY: &str = "x-special/gnome-copied-files";
pub(crate) const SECRET: &str = "x-kde-passwordManagerHint";
pub(crate) const ARE_CUT: &str = "application/x-kde-cutselection";
pub(crate) const TEXT: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
    "TEXT",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    pub paths: Vec<PathBuf>,
    pub are_cut: bool,
}

#[derive(Debug)]
pub(crate) struct Given {
    pub text: Arc<str>,
    pub files: Option<Files>,
    kinds: Vec<(String, Arc<str>)>,
}

impl Given {
    pub fn of_text(text: &str) -> Self {
        let text: Arc<str> = Arc::from(text);

        Self {
            kinds: of_text(&text).collect(),
            text,
            files: None,
        }
    }

    pub fn of_files(files: &Files) -> Self {
        let addresses: Vec<String> = files.paths.iter().map(|path| address_of(path)).collect();
        let paths: Vec<String> = files
            .paths
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        let why = if files.are_cut { "cut" } else { "copy" };
        let said: Arc<str> = Arc::from(if files.are_cut { "1" } else { "0" });
        let text: Arc<str> = Arc::from(paths.join("\n"));
        let list: String = addresses
            .iter()
            .map(|address| format!("{address}\r\n"))
            .collect();

        let of_files = [
            (FILES, Arc::from(list)),
            (
                FILES_AND_WHY,
                Arc::from(format!("{why}\n{}", addresses.join("\n"))),
            ),
            (ARE_CUT, said),
        ];

        Self {
            kinds: of_files
                .into_iter()
                .map(|(kind, said)| (kind.to_owned(), said))
                .chain(of_text(&text))
                .collect(),
            text,
            files: Some(files.clone()),
        }
    }

    pub fn kinds(&self) -> impl Iterator<Item = String> {
        self.kinds
            .iter()
            .map(|(kind, _)| kind.clone())
            .chain([kind_of_ours()])
    }

    pub fn said_as(&self, kind: &str) -> Option<Arc<str>> {
        self.kinds
            .iter()
            .find(|(known, _)| known == kind)
            .map(|(_, said)| Arc::clone(said))
    }
}

pub(crate) fn kind_of_ours() -> String {
    format!("application/x-vde-copy-{}", process::id())
}

fn of_text(text: &Arc<str>) -> impl Iterator<Item = (String, Arc<str>)> {
    TEXT.into_iter()
        .map(|kind| (kind.to_owned(), Arc::clone(text)))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{ARE_CUT, FILES, FILES_AND_WHY, Files, Given};

    #[test]
    fn files_are_given_as_every_kind_other_file_managers_read() {
        let given = Given::of_files(&Files {
            paths: vec![PathBuf::from("/a b"), PathBuf::from("/c")],
            are_cut: true,
        });
        let said = |kind| given.said_as(kind).map(|said| said.to_string());

        assert_eq!(
            said(FILES).as_deref(),
            Some("file:///a%20b\r\nfile:///c\r\n")
        );
        assert_eq!(
            said(FILES_AND_WHY).as_deref(),
            Some("cut\nfile:///a%20b\nfile:///c")
        );
        assert_eq!(said(ARE_CUT).as_deref(), Some("1"));
        assert_eq!(said("text/plain").as_deref(), Some("/a b\n/c"));
        assert_eq!(said("image/png"), None);
    }
}
