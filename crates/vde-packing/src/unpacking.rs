use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

use rustix::fs::{Gid, OFlags, Uid};
use vde_core::Secret;

use crate::{
    error::{Error, Result},
    kind::Kind,
    names::{Splits, name_without_ending, placed},
    seven,
    streams::squeezed,
    tar::{TarReader, TarSort},
    tree::{Limits, PIECE, Tree, Unpacked, Why, discard},
    watching::{Followed, Unwatched, Watching},
    zipped,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owner {
    pub person: u32,
    pub group: u32,
}

#[derive(Clone, Copy)]
pub struct Reading<'a> {
    pub owner: Option<Owner>,
    pub password: Option<&'a Secret>,
    pub limits: Limits,
    pub watching: &'a dyn Watching,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    File,
    Folder,
    Link,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: PathBuf,
    pub size: u64,
    pub changed: Option<i64>,
    pub sort: Sort,
    pub is_locked: bool,
}

impl Owner {
    pub(crate) fn ids(self) -> (Option<Uid>, Option<Gid>) {
        (
            Some(Uid::from_raw(self.person)),
            Some(Gid::from_raw(self.group)),
        )
    }
}

impl Default for Reading<'_> {
    fn default() -> Self {
        Self {
            owner: None,
            password: None,
            limits: Limits::default(),
            watching: &Unwatched,
        }
    }
}

pub fn list(path: &Path, reading: &Reading) -> Result<Vec<Listed>> {
    let (file, kind) = told(path)?;

    let listed = match kind {
        Kind::Zip => zipped::listed(path, file, reading),
        Kind::SevenZip => seven::listed(path, file, reading),

        Kind::Tar | Kind::TarGzip | Kind::TarXz | Kind::TarZstd | Kind::TarBzip2 => {
            listed_tar(path, file, kind, reading)
        }

        Kind::Gzip | Kind::Xz | Kind::Zstd | Kind::Bzip2 => listed_alone(path, file, kind, reading),
        Kind::Rar => Err(Error::Rar {
            path: path.to_path_buf(),
        }),
    };

    listed.map_err(|error| unless_stopped(error, reading.watching))
}

pub fn unpack(path: &Path, into: &Path, reading: &Reading) -> Result<Unpacked> {
    let (file, kind) = told(path)?;

    if kind == Kind::Rar {
        return Err(Error::Rar {
            path: path.to_path_buf(),
        });
    }

    fs::create_dir(into).map_err(|source| Error::written(into, source))?;

    let unpacked = Tree::new(path, into, reading).and_then(|mut tree| {
        match kind {
            Kind::Zip => zipped::unpack(&mut tree, path, file, reading)?,
            Kind::SevenZip => seven::unpack(&mut tree, path, file, reading)?,

            Kind::Tar | Kind::TarGzip | Kind::TarXz | Kind::TarZstd | Kind::TarBzip2 => {
                unpack_tar(&mut tree, path, file, kind, reading)?;
            }

            Kind::Gzip | Kind::Xz | Kind::Zstd | Kind::Bzip2 => {
                unpack_alone(&mut tree, path, file, kind, reading)?;
            }

            Kind::Rar => {}
        }

        tree.finish()
    });

    if unpacked.is_err() {
        discard(into);
    }

    unpacked.map_err(|error| unless_stopped(error, reading.watching))
}

pub(crate) fn opened(path: &Path) -> Result<File> {
    let failed = |source| Error::read(path, source);
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits().cast_signed())
        .open(path)
        .map_err(failed)?;

    if !file.metadata().map_err(failed)?.is_file() {
        return Err(Error::not_an_archive(path));
    }

    Ok(file)
}

fn told(path: &Path) -> Result<(File, Kind)> {
    let mut file = opened(path)?;

    let kind = Kind::of_the_file(&mut file)
        .map_err(|source| Error::read(path, source))?
        .ok_or_else(|| Error::not_an_archive(path))?;

    Ok((file, kind))
}

fn unless_stopped(error: Error, watching: &dyn Watching) -> Error {
    if watching.is_stopped() {
        Error::Stopped
    } else {
        error
    }
}

fn unsqueezed<'a>(
    path: &Path,
    file: File,
    kind: Kind,
    watching: &'a dyn Watching,
) -> Result<Box<dyn Read + 'a>> {
    let whole = file
        .metadata()
        .map_err(|source| Error::read(path, source))?
        .len();
    let followed = Followed::counting(file, watching);

    watching.expect(whole);

    match kind.squeeze() {
        Some(squeeze) => squeezed(squeeze, followed).map_err(|source| Error::damaged(path, source)),
        None => Ok(Box::new(io::BufReader::with_capacity(PIECE, followed))),
    }
}

pub fn poured_from<'a>(path: &Path, watching: &'a dyn Watching) -> Result<Box<dyn Read + 'a>> {
    let mut file = opened(path)?;

    let kind = Kind::of_the_file(&mut file).map_err(|source| Error::read(path, source))?;
    let followed = Followed::counting(file, watching);

    let squeeze = match kind {
        None => None,
        Some(kind @ (Kind::Gzip | Kind::Xz | Kind::Zstd | Kind::Bzip2)) => kind.squeeze(),
        Some(_) => return Err(Error::holds_files(path)),
    };

    match squeeze {
        Some(squeeze) => squeezed(squeeze, followed).map_err(|source| Error::damaged(path, source)),
        None => Ok(Box::new(followed)),
    }
}

fn unpack_tar(
    tree: &mut Tree,
    path: &Path,
    file: File,
    kind: Kind,
    reading: &Reading,
) -> Result<()> {
    const RUNS: u32 = 0o111;

    let damaged = |source| Error::damaged(path, source);
    let mut tar = TarReader::new(unsqueezed(path, file, kind, reading.watching)?);

    while let Some(entry) = tar.next_entry().map_err(damaged)? {
        let unsafe_name = || Error::UnsafeName {
            path: path.to_path_buf(),
            name: String::from_utf8_lossy(&entry.name).into_owned(),
        };
        let Some(place) = placed(&entry.name, Splits::AtSlashes).map_err(|_| unsafe_name())? else {
            if entry.sort == TarSort::Folder {
                continue;
            }

            return Err(unsafe_name());
        };
        let changed = Some(entry.changed);

        match entry.sort {
            TarSort::Folder => tree.folder(&place, changed)?,

            TarSort::File => {
                let runs = entry.mode & RUNS != 0;

                tree.file(&place, changed, runs, &mut tar, &damaged)?;
            }

            TarSort::Link => tree.link(place, entry.link, changed)?,

            TarSort::HardLink => {
                let target = placed(&entry.link, Splits::AtSlashes).ok().flatten();

                tree.hard_link(&place, target.as_deref())?;
            }

            TarSort::Device => tree.leave_out(&place, Why::Device)?,

            TarSort::Sparse => {
                return Err(Error::Sparse {
                    path: path.to_path_buf(),
                    name: place.to_string_lossy().into_owned(),
                });
            }
        }
    }

    tar.drain().map_err(damaged)
}

fn unpack_alone(
    tree: &mut Tree,
    path: &Path,
    file: File,
    kind: Kind,
    reading: &Reading,
) -> Result<()> {
    let changed = file.metadata().ok().map(|about| about.mtime());
    let name = name_without_ending(path.file_name().unwrap_or_default());
    let mut source = unsqueezed(path, file, kind, reading.watching)?;

    tree.file(Path::new(&name), changed, false, &mut source, &|source| {
        Error::damaged(path, source)
    })
}

fn listed_tar(path: &Path, file: File, kind: Kind, reading: &Reading) -> Result<Vec<Listed>> {
    let damaged = |source| Error::damaged(path, source);
    let mut tar = TarReader::new(unsqueezed(path, file, kind, reading.watching)?);
    let mut listed = Vec::new();

    while let Some(entry) = tar.next_entry().map_err(damaged)? {
        fits(path, &listed, reading)?;
        listed.push(Listed {
            name: PathBuf::from(OsStr::from_bytes(&entry.name)),
            size: entry.size,
            changed: Some(entry.changed),
            sort: match entry.sort {
                TarSort::File | TarSort::HardLink | TarSort::Sparse => Sort::File,
                TarSort::Folder => Sort::Folder,
                TarSort::Link => Sort::Link,
                TarSort::Device => Sort::Other,
            },
            is_locked: false,
        });
    }

    tar.drain().map_err(damaged)?;
    Ok(listed)
}

fn listed_alone(path: &Path, file: File, kind: Kind, reading: &Reading) -> Result<Vec<Listed>> {
    let changed = file.metadata().ok().map(|about| about.mtime());
    let name = name_without_ending(path.file_name().unwrap_or_default());
    let mut source = unsqueezed(path, file, kind, reading.watching)?;
    let size =
        io::copy(&mut source, &mut io::sink()).map_err(|source| Error::damaged(path, source))?;

    Ok(vec![Listed {
        name: PathBuf::from(name),
        size,
        changed,
        sort: Sort::File,
        is_locked: false,
    }])
}

pub(crate) fn fits(path: &Path, listed: &[Listed], reading: &Reading) -> Result<()> {
    if listed.len() as u64 >= reading.limits.most_entries {
        return Err(Error::TooMany {
            path: path.to_path_buf(),
            most: reading.limits.most_entries,
        });
    }

    Ok(())
}
