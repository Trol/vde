use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::{self, BufWriter, Read, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

use flate2::{Compression, write::GzEncoder};
use jiff::{Timestamp, tz::TimeZone};
use lzma_rust2::{XzOptions, XzWriter};
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, fchown, openat2};
use serde::{Deserialize, Serialize};
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, NtTime};
use zip::{CompressionMethod, ZipWriter, result::ZipError, write::FullFileOptions};

use crate::{
    error::{Error, Result},
    tar::{TarEntry, TarSort, TarWriter},
    tree::{LeftOut, PIECE, Why},
    unpacking::Owner,
    watching::{HeldUp, Watching},
};

const LINK_MODE: u32 = 0o120_000;
const FOLDER_MODE: u32 = 0o040_000;
const FILE_MODE: u32 = 0o100_000;
const EVERY_PERMISSION: u32 = 0o777;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Format {
    Zip,
    TarGzip,
    TarXz,
    SevenZip,
}

#[derive(Debug)]
enum What {
    Folder,
    File,
    Link(Vec<u8>),
}

#[derive(Debug)]
struct Item {
    path: PathBuf,
    name: Vec<u8>,
    what: What,
    size: u64,
    mode: u32,
    changed: i64,
}

struct Gathered<'a> {
    items: Vec<Item>,
    left_out: Vec<LeftOut>,
    made: (u64, u64),
    watching: &'a dyn Watching,
}

struct Source<'a> {
    file: File,
    left: u64,
    fault: Option<Fault>,
    watching: &'a dyn Watching,
}

enum Fault {
    Changed,
    Read(io::Error),
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Zip, Self::TarGzip, Self::TarXz, Self::SevenZip];

    pub const fn ending(self) -> &'static str {
        match self {
            Self::Zip => ".zip",
            Self::TarGzip => ".tar.gz",
            Self::TarXz => ".tar.xz",
            Self::SevenZip => ".7z",
        }
    }
}

impl Gathered<'_> {
    fn take(&mut self, path: PathBuf, name: Vec<u8>) -> Result<()> {
        if self.watching.is_stopped() {
            return Err(Error::Stopped);
        }

        let read = |source| Error::read(&path, source);
        let about = fs::symlink_metadata(&path).map_err(read)?;

        if (about.dev(), about.ino()) == self.made {
            return Ok(());
        }

        let kind = about.file_type();
        let what = if kind.is_dir() {
            What::Folder
        } else if kind.is_file() {
            What::File
        } else if kind.is_symlink() {
            What::Link(
                fs::read_link(&path)
                    .map_err(read)?
                    .into_os_string()
                    .into_vec(),
            )
        } else {
            self.left_out.push(LeftOut {
                name: PathBuf::from(OsString::from_vec(name)),
                why: Why::Device,
            });
            return Ok(());
        };
        let is_folder = matches!(what, What::Folder);

        self.items.push(Item {
            size: if matches!(what, What::File) {
                about.len()
            } else {
                0
            },
            mode: about.permissions().mode() & EVERY_PERMISSION,
            changed: about.mtime(),
            what,
            name: name.clone(),
            path: path.clone(),
        });

        if is_folder {
            let mut inside = fs::read_dir(&path)
                .and_then(|entries| {
                    entries
                        .map(|entry| entry.map(|entry| entry.file_name()))
                        .collect::<io::Result<Vec<OsString>>>()
                })
                .map_err(|source| Error::read(&path, source))?;

            inside.sort();

            for child in inside {
                let name = [name.as_slice(), b"/", child.as_bytes()].concat();

                self.take(path.join(child), name)?;
            }
        }

        Ok(())
    }
}

impl<'a> Source<'a> {
    fn of(item: &Item, watching: &'a dyn Watching) -> Result<Self> {
        let failed = |source| Error::read(&item.path, source);
        let file = File::from(
            openat2(
                CWD,
                &item.path,
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
                ResolveFlags::NO_SYMLINKS,
            )
            .map_err(|errno| failed(errno.into()))?,
        );

        if !file.metadata().map_err(failed)?.is_file() {
            return Err(Error::Changed {
                path: item.path.clone(),
            });
        }

        watching.at(item.path.file_name().unwrap_or_default());

        Ok(Self {
            file,
            left: item.size,
            fault: None,
            watching,
        })
    }

    fn blame(self, path: &Path, to: &Path, otherwise: io::Error) -> Error {
        match self.fault {
            Some(Fault::Changed) => Error::Changed {
                path: path.to_path_buf(),
            },
            Some(Fault::Read(source)) => Error::read(path, source),
            None => Error::written(to, otherwise),
        }
    }
}

impl Read for Source<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.watching.is_stopped() {
            return Err(io::Error::other(HeldUp));
        }

        let wanted = usize::try_from(self.left)
            .unwrap_or(usize::MAX)
            .min(buffer.len());

        if wanted == 0 {
            return Ok(0);
        }

        match self.file.read(&mut buffer[..wanted]) {
            Ok(0) => {
                self.fault = Some(Fault::Changed);
                Err(io::ErrorKind::UnexpectedEof.into())
            }

            Ok(read) => {
                self.left -= read as u64;
                self.watching.advance(read as u64);
                Ok(read)
            }

            Err(error) if error.kind() == io::ErrorKind::Interrupted => Err(error),

            Err(error) => {
                let kind = error.kind();

                self.fault = Some(Fault::Read(error));
                Err(kind.into())
            }
        }
    }
}

pub fn pack(
    sources: &[PathBuf],
    to: &Path,
    format: Format,
    owner: Option<Owner>,
    watching: &dyn Watching,
) -> Result<Vec<LeftOut>> {
    let written = |source| Error::written(to, source);
    let made = File::create_new(to).map_err(written)?;

    let given = match owner.map(Owner::ids) {
        Some((person, group)) => {
            fchown(&made, person, group).map_err(|errno| written(errno.into()))
        }

        None => Ok(()),
    };
    let packed = given.and_then(|()| packed_into(made, sources, to, format, watching));

    if packed.is_err() {
        let _ = fs::remove_file(to);
    }

    packed.map_err(|error| {
        if watching.is_stopped() {
            Error::Stopped
        } else {
            error
        }
    })
}

fn packed_into(
    made: File,
    sources: &[PathBuf],
    to: &Path,
    format: Format,
    watching: &dyn Watching,
) -> Result<Vec<LeftOut>> {
    let written = |source| Error::written(to, source);
    let about = made.metadata().map_err(written)?;
    let mut gathered = Gathered {
        items: Vec::new(),
        left_out: Vec::new(),
        made: (about.dev(), about.ino()),
        watching,
    };
    let mut taken = HashSet::new();

    for source in sources {
        let (path, name) = without_links_above(source)?;
        let name = free_name(&name, &mut taken);

        gathered.take(path, name)?;
    }

    watching.expect(gathered.items.iter().map(|item| item.size).sum());

    let items = &gathered.items;

    match format {
        Format::Zip => write_zip(items, made, to, watching)?,
        Format::SevenZip => write_seven(items, made, to, watching)?,

        Format::TarGzip => {
            let squeezed = GzEncoder::new(BufWriter::new(made), Compression::default());

            write_tar(items, TarWriter::new(squeezed), to, watching)?
                .finish()
                .and_then(|mut file| file.flush())
                .map_err(written)?;
        }

        Format::TarXz => {
            let squeezed =
                XzWriter::new(BufWriter::new(made), XzOptions::with_preset(6)).map_err(written)?;

            write_tar(items, TarWriter::new(squeezed), to, watching)?
                .finish()
                .and_then(|mut file| file.flush())
                .map_err(written)?;
        }
    }

    Ok(gathered.left_out)
}

fn without_links_above(path: &Path) -> Result<(PathBuf, OsString)> {
    let read = |source| Error::read(path, source);
    let (folder, name) = path
        .parent()
        .zip(path.file_name())
        .ok_or_else(|| read(io::ErrorKind::InvalidInput.into()))?;

    let folder = fs::canonicalize(folder).map_err(read)?;

    Ok((folder.join(name), name.to_os_string()))
}

fn free_name(name: &OsStr, taken: &mut HashSet<Vec<u8>>) -> Vec<u8> {
    let bytes = name.as_bytes();
    let ending = bytes
        .iter()
        .rposition(|byte| *byte == b'.')
        .filter(|at| *at > 0)
        .unwrap_or(bytes.len());

    let numbered = |number: u32| {
        let suffix = format!(" ({number})");

        [&bytes[..ending], suffix.as_bytes(), &bytes[ending..]].concat()
    };
    let free = std::iter::once(bytes.to_vec())
        .chain((2..).map(numbered))
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| bytes.to_vec());

    taken.insert(free.clone());
    free
}

fn poured(item: &Item, into: &mut dyn Write, to: &Path, watching: &dyn Watching) -> Result<()> {
    let mut source = Source::of(item, watching)?;
    let mut piece = vec![0; PIECE];

    loop {
        let read = match source.read(&mut piece) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(source.blame(&item.path, to, error)),
        };

        into.write_all(&piece[..read])
            .map_err(|source| Error::written(to, source))?;
    }
}

fn write_tar<W: Write>(
    items: &[Item],
    mut tar: TarWriter<W>,
    to: &Path,
    watching: &dyn Watching,
) -> Result<W> {
    let written = |source| Error::written(to, source);

    for item in items {
        let mut name = item.name.clone();

        let (sort, link) = match &item.what {
            What::Folder => {
                name.push(b'/');
                (TarSort::Folder, Vec::new())
            }

            What::File => (TarSort::File, Vec::new()),
            What::Link(target) => (TarSort::Link, target.clone()),
        };

        tar.begin(&TarEntry {
            name,
            sort,
            link,
            size: item.size,
            mode: item.mode,
            changed: item.changed,
        })
        .map_err(written)?;

        if matches!(item.what, What::File) {
            poured(item, &mut tar, to, watching)?;
            tar.pad(item.size).map_err(written)?;
        }
    }

    tar.finish().map_err(written)
}

fn text_of<'a>(item: &Item, bytes: &'a [u8]) -> Result<&'a str> {
    std::str::from_utf8(bytes).map_err(|_| Error::NameNotText {
        path: item.path.clone(),
    })
}

fn zip_not_written(to: &Path, source: ZipError) -> Error {
    match source {
        ZipError::Io(source) => Error::written(to, source),
        source => Error::ZipNotWritten {
            path: to.to_path_buf(),
            source,
        },
    }
}

fn zip_options(item: &Item, to: &Path) -> Result<FullFileOptions<'static, 'static>> {
    const EXTENDED_TIMESTAMP: u16 = 0x5455;
    const HOLDS_WHEN_CHANGED: u8 = 1;
    const NEEDS_LARGE: u64 = 0xf000_0000;

    let mut options = FullFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(item.mode)
        .large_file(item.size >= NEEDS_LARGE);

    if let Some(time) = local_time(item.changed) {
        options = options.last_modified_time(time);
    }

    if let Ok(seconds) = i32::try_from(item.changed) {
        let mut field = vec![HOLDS_WHEN_CHANGED];

        field.extend_from_slice(&seconds.to_le_bytes());
        options
            .add_extra_field(EXTENDED_TIMESTAMP, field, false)
            .map_err(|source| zip_not_written(to, source))?;
    }

    Ok(options)
}

fn local_time(changed: i64) -> Option<zip::DateTime> {
    let time = Timestamp::from_second(changed)
        .ok()?
        .to_zoned_datetime(TimeZone::system());

    zip::DateTime::from_date_and_time(
        u16::try_from(time.year()).ok()?,
        u8::try_from(time.month()).ok()?,
        u8::try_from(time.day()).ok()?,
        u8::try_from(time.hour()).ok()?,
        u8::try_from(time.minute()).ok()?,
        u8::try_from(time.second()).ok()?,
    )
    .ok()
}

fn write_zip(items: &[Item], file: File, to: &Path, watching: &dyn Watching) -> Result<()> {
    let fault = |source| zip_not_written(to, source);
    let mut zip = ZipWriter::new(file);

    for item in items {
        let name = text_of(item, &item.name)?;
        let options = zip_options(item, to)?;

        match &item.what {
            What::Folder => zip.add_directory(name, options).map_err(fault)?,
            What::Link(target) => zip
                .add_symlink(name, text_of(item, target)?, options)
                .map_err(fault)?,

            What::File => {
                zip.start_file(name, options).map_err(fault)?;
                poured(item, &mut zip, to, watching)?;
            }
        }
    }

    zip.finish().map_err(fault)?;
    Ok(())
}

fn write_seven(items: &[Item], file: File, to: &Path, watching: &dyn Watching) -> Result<()> {
    const UNIX_ATTRIBUTES: u32 = 0x8000;
    const AS_A_FOLDER: u32 = 0x10;
    const AS_A_FILE: u32 = 0x20;
    const SECONDS_BEFORE_UNIX: i64 = 11_644_473_600;
    const TICKS_A_SECOND: u64 = 10_000_000;

    let fault = |source| seven_not_written(to, source);
    let mut seven = ArchiveWriter::new(file).map_err(fault)?;

    for item in items {
        let name = text_of(item, &item.name)?;
        let (mode, attribute) = match item.what {
            What::Folder => (FOLDER_MODE, AS_A_FOLDER),
            What::File => (FILE_MODE, AS_A_FILE),
            What::Link(_) => (LINK_MODE, AS_A_FILE),
        };
        let mut entry = if matches!(item.what, What::Folder) {
            ArchiveEntry::new_directory(name)
        } else {
            ArchiveEntry::new_file(name)
        };

        entry.has_windows_attributes = true;
        entry.windows_attributes = attribute | UNIX_ATTRIBUTES | ((mode | item.mode) << 16);

        if let Some(ticks) = item
            .changed
            .checked_add(SECONDS_BEFORE_UNIX)
            .and_then(|seconds| u64::try_from(seconds).ok())
            .and_then(|seconds| seconds.checked_mul(TICKS_A_SECOND))
        {
            entry.has_last_modified_date = true;
            entry.last_modified_date = NtTime::from(ticks);
        }

        match &item.what {
            What::Folder => seven
                .push_archive_entry(entry, None::<&[u8]>)
                .map_err(fault)?,
            What::Link(target) => seven
                .push_archive_entry(entry, Some(target.as_slice()))
                .map_err(fault)?,

            What::File if item.size == 0 => {
                entry.has_stream = false;
                seven
                    .push_archive_entry(entry, None::<&[u8]>)
                    .map_err(fault)?
            }

            What::File => {
                let mut source = Source::of(item, watching)?;

                match seven.push_archive_entry(entry, Some(&mut source)) {
                    Ok(pushed) => pushed,

                    Err(error) => {
                        return Err(match source.fault {
                            None => seven_not_written(to, error),
                            Some(_) => source.blame(&item.path, to, io::ErrorKind::Other.into()),
                        });
                    }
                }
            }
        };
    }

    seven
        .finish()
        .map_err(|source| Error::written(to, source))?;
    Ok(())
}

fn seven_not_written(to: &Path, source: sevenz_rust2::Error) -> Error {
    match source {
        sevenz_rust2::Error::Io(source, _) => Error::written(to, source),
        source => Error::SevenZipNotWritten {
            path: to.to_path_buf(),
            source: Box::new(source),
        },
    }
}
