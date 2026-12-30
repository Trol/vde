use std::{
    cmp::Reverse,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

use crate::error::{Error, Result};

pub struct Entry {
    pub name: OsString,
    pub is_folder: bool,
}

pub struct Folder {
    pub path: PathBuf,
    pub entries: Vec<Entry>,
}

impl Folder {
    pub fn read(path: PathBuf) -> Result<Self> {
        match entries_of(&path) {
            Ok(entries) => Ok(Self { path, entries }),
            Err(source) => Err(Error::Read { path, source }),
        }
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or(self.path.as_os_str())
            .to_string_lossy()
            .into_owned()
    }
}

fn entries_of(path: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = fs::read_dir(path)?
        .map(|entry| {
            let entry = entry?;

            Ok(Entry {
                name: entry.file_name(),
                is_folder: entry.path().is_dir(),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;

    entries.sort_by(|one, other| {
        (Reverse(one.is_folder), &one.name).cmp(&(Reverse(other.is_folder), &other.name))
    });

    Ok(entries)
}
