use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use rustix::fs::OFlags;
use vde_toolkit::{
    document::{self, Format, Rope, decoded, encoded},
    syntax::Language,
};
use vde_work::{Asked, Choosing, Chosen, Stamp, Unsaved, Wanted, answered_by, saved};

use crate::words;

const MOST_BYTES: u64 = 1 << 30;

#[derive(Debug, thiserror::Error)]
pub enum Unread {
    #[error("{}", words::not_read())]
    Read(#[source] io::Error),
    #[error("{}", words::not_a_file())]
    NotAFile,
    #[error("{}", words::too_large(MOST_BYTES >> 20))]
    TooLarge,
    #[error(transparent)]
    NotText(#[from] document::Error),
}

#[derive(Debug, Default)]
pub struct Held {
    pub text: Rope,
    pub format: Format,
    pub stamp: Option<Stamp>,
    pub real: PathBuf,
    pub chosen: Option<Language>,
}

impl Unread {
    pub fn told(&self) -> String {
        match std::error::Error::source(self) {
            Some(source) => format!("{self}: {source}"),
            None => self.to_string(),
        }
    }
}

pub fn read(path: &Path) -> Result<Held, Unread> {
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(path);

    let file = match opened {
        Ok(file) => file,

        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Held {
                real,
                ..Held::default()
            });
        }

        Err(error) => return Err(Unread::Read(error)),
    };
    let about = file.metadata().map_err(Unread::Read)?;

    if !about.is_file() {
        return Err(Unread::NotAFile);
    }

    if about.len() > MOST_BYTES {
        return Err(Unread::TooLarge);
    }

    let stamp = Stamp::of_open(&file).map_err(Unread::Read)?;
    let mut bytes = Vec::with_capacity(about.len() as usize);

    file.take(MOST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(Unread::Read)?;

    if bytes.len() as u64 > MOST_BYTES {
        return Err(Unread::TooLarge);
    }

    let (text, format) = decoded(bytes)?;

    Ok(Held {
        text,
        format,
        stamp: Some(stamp),
        real,
        chosen: None,
    })
}

pub fn write(
    path: &Path,
    text: &Rope,
    format: Format,
    expected: Option<Option<Stamp>>,
) -> Result<Stamp, Unsaved> {
    saved(path, expected, |mut into: &mut dyn Write| {
        encoded(text, format, &mut into)
    })
}

fn chosen(choosing: &Choosing) -> io::Result<Vec<PathBuf>> {
    let mut told = Vec::new();

    choosing.told(&mut told)?;

    let arguments = [Choosing::ASKED_BY.to_owned()];
    let Some(answer) = answered_by("vde-files", arguments, &told, &Asked::default())? else {
        return Ok(Vec::new());
    };

    Ok(Chosen::heard(answer.as_slice())?.paths)
}

pub fn files_to_open(folder: Option<PathBuf>) -> io::Result<Vec<PathBuf>> {
    chosen(&Choosing {
        title: words::open_a_text().to_owned(),
        wanted: Wanted::Files { several: true },
        folder,
        ..Choosing::default()
    })
}

pub fn place_to_save(folder: Option<PathBuf>, name: String) -> io::Result<Option<PathBuf>> {
    let paths = chosen(&Choosing {
        title: words::save_the_text().to_owned(),
        wanted: Wanted::ANewFile { name },
        folder,
        ..Choosing::default()
    })?;

    Ok(paths.into_iter().next())
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process};

    use vde_toolkit::document::{self, Ending};

    use super::{Unread, read, write};

    fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("vde-editor-disk-{name}-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_file_is_read_and_saved_as_it_was_written() {
        let folder = folder("kept");
        let path = folder.join("a.txt");
        let bytes = b"\xef\xbb\xbfone\r\ntwo\r\n";

        fs::write(&path, bytes).unwrap();

        let held = read(&path).unwrap();

        assert_eq!(held.format.ending, Ending::CrLf);

        write(&path, &held.text, held.format, Some(held.stamp)).unwrap();

        assert_eq!(fs::read(&path).unwrap(), bytes);

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn what_is_not_there_is_empty_and_what_is_no_text_or_file_is_refused() {
        let folder = folder("refused");
        let program = folder.join("program");

        fs::write(&program, b"\x7fELF\0\0").unwrap();

        let new = read(&folder.join("new.txt")).unwrap();

        assert_eq!((new.text.len(), new.stamp), (0, None));
        assert!(matches!(
            read(&program),
            Err(Unread::NotText(document::Error::NotText { at: 4 }))
        ));
        assert!(matches!(read(&folder), Err(Unread::NotAFile)));
        assert!(matches!(read("/dev/zero".as_ref()), Err(Unread::NotAFile)));

        fs::remove_dir_all(&folder).unwrap();
    }
}
