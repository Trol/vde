use std::{
    ffi::OsString,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    process,
    sync::Arc,
};

pub(crate) const FILES: &str = "text/uri-list";
pub(crate) const FILES_AND_WHY: &str = "x-special/gnome-copied-files";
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

pub fn address_of(path: &Path) -> String {
    let mut address = "file://".to_owned();

    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~!$&'()*+,;=:@".contains(byte) {
            address.push(char::from(*byte));
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }

    address
}

pub fn path_of(address: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://")?;
    let path = rest.get(rest.find('/')?..)?;

    Some(PathBuf::from(OsString::from_vec(without_percents(path))))
}

pub(crate) fn without_percents(path: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();

    while let Some((byte, after)) = rest.split_first() {
        let escaped = (*byte == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());

        match escaped {
            Some(escaped) => {
                bytes.push(escaped);
                rest = &after[2..];
            }

            None => {
                bytes.push(*byte);
                rest = after;
            }
        }
    }

    bytes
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
    use std::path::{Path, PathBuf};

    use super::{ARE_CUT, FILES, FILES_AND_WHY, Files, Given, address_of, path_of};

    #[test]
    fn a_path_becomes_an_address_and_comes_back() {
        for (path, address) in [
            ("/a b/ü", "file:///a%20b/%C3%BC"),
            ("/50%", "file:///50%25"),
            ("/", "file:///"),
        ] {
            assert_eq!(address_of(Path::new(path)), address);
            assert_eq!(path_of(address), Some(PathBuf::from(path)));
        }

        assert_eq!(path_of("smb://host/share"), None);
        assert_eq!(path_of("file://host/a"), Some(PathBuf::from("/a")));
    }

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
