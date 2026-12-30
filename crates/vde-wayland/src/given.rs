use std::{path::PathBuf, process, sync::Arc};

use vde_core::{Secret, address_of};

use crate::transfer;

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

#[derive(Clone, Debug)]
pub(crate) enum Said {
    Open(Arc<str>),
    Secret(Arc<Secret>),
}

#[derive(Debug)]
pub(crate) struct Given {
    pub text: Said,
    pub files: Option<Files>,
    kinds: Vec<(String, Said)>,
}

impl Said {
    pub fn reveal(&self) -> &str {
        match self {
            Self::Open(text) => text,
            Self::Secret(secret) => secret.reveal(),
        }
    }
}

impl transfer::Bytes for Said {
    fn as_bytes(&self) -> &[u8] {
        self.reveal().as_bytes()
    }
}

impl Given {
    pub fn of_text(text: &str) -> Self {
        let text = Said::Open(Arc::from(text));

        Self {
            kinds: of_text(&text).collect(),
            text,
            files: None,
        }
    }

    pub fn of_a_secret(secret: &Secret) -> Self {
        const SAYS_SO: &str = "secret";

        let text = Said::Secret(Arc::new(secret.clone()));
        let mark = (SECRET.to_owned(), Said::Open(Arc::from(SAYS_SO)));

        Self {
            kinds: of_text(&text).chain([mark]).collect(),
            text,
            files: None,
        }
    }

    pub const fn is_a_secret(&self) -> bool {
        matches!(self.text, Said::Secret(_))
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
        let text = Said::Open(Arc::from(paths.join("\n")));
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
                .map(|(kind, said)| (kind.to_owned(), Said::Open(said)))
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

    pub fn said_as(&self, kind: &str) -> Option<Said> {
        self.kinds
            .iter()
            .find(|(known, _)| known == kind)
            .map(|(_, said)| said.clone())
    }
}

pub(crate) fn kind_of_ours() -> String {
    format!("application/x-vde-copy-{}", process::id())
}

fn of_text(text: &Said) -> impl Iterator<Item = (String, Said)> {
    TEXT.into_iter().map(|kind| (kind.to_owned(), text.clone()))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use vde_core::Secret;

    use super::{ARE_CUT, FILES, FILES_AND_WHY, Files, Given, SECRET, TEXT};

    #[test]
    fn a_secret_is_given_as_text_with_the_mark_that_keeps_it_out_of_the_history() {
        let given = Given::of_a_secret(&Secret::of("hunter2"));
        let said = |kind: &str| given.said_as(kind).map(|said| said.reveal().to_owned());

        assert!(given.is_a_secret());
        assert!(!Given::of_text("hunter2").is_a_secret());
        assert_eq!(said(SECRET).as_deref(), Some("secret"));
        assert!(
            TEXT.iter()
                .all(|kind| said(kind).as_deref() == Some("hunter2"))
        );
        assert!(given.kinds().any(|kind| kind == SECRET));
        assert!(!Given::of_text("hunter2").kinds().any(|kind| kind == SECRET));
        assert!(!format!("{given:?}").contains("hunter2"));
    }

    #[test]
    fn files_are_given_as_every_kind_other_file_managers_read() {
        let given = Given::of_files(&Files {
            paths: vec![PathBuf::from("/a b"), PathBuf::from("/c")],
            are_cut: true,
        });
        let said = |kind| given.said_as(kind).map(|said| said.reveal().to_owned());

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
