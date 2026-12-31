use std::{fmt, fs::File, io, os::unix::fs::FileExt, path::Path};

use rustix::fs::{FileType, Mode, OFlags, fstat, open};

use crate::{
    icc::{self, ReadError},
    measured::Measured,
};

pub const MOST_PROFILE_BYTES: u64 = 32 << 20;

#[derive(Debug)]
pub enum FileError {
    NotRead(io::Error),
    NotAFile,
    TooLarge { length: u64 },
    NotAProfile(icc::Error),
}

#[derive(Debug)]
pub struct ProfileFile {
    file: File,
    length: u64,
}

impl ProfileFile {
    pub fn open(path: &Path) -> Result<Self, FileError> {
        let not_read = |errno: rustix::io::Errno| FileError::NotRead(errno.into());

        let file = open(
            path,
            OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map(File::from)
        .map_err(not_read)?;
        let held = fstat(&file).map_err(not_read)?;

        if FileType::from_raw_mode(held.st_mode) != FileType::RegularFile {
            return Err(FileError::NotAFile);
        }

        let length = held.st_size.unsigned_abs();

        if length > MOST_PROFILE_BYTES {
            return Err(FileError::TooLarge { length });
        }

        Ok(Self { file, length })
    }

    pub fn measured(&self) -> Result<Measured, FileError> {
        Measured::read_from(self.length, |at, into| self.file.read_exact_at(into, at)).map_err(
            |error| match error {
                ReadError::Io(source) => FileError::NotRead(source),
                ReadError::Profile(source) => FileError::NotAProfile(source),
            },
        )
    }

    pub fn bytes(&self) -> Result<Vec<u8>, FileError> {
        let mut bytes = vec![0; self.length as usize];

        self.file
            .read_exact_at(&mut bytes, 0)
            .map_err(FileError::NotRead)?;
        Ok(bytes)
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRead(_) => f.write_str("the profile cannot be read"),
            Self::NotAFile => f.write_str("the profile is no regular file"),

            Self::TooLarge { length } => write!(
                f,
                "the profile has {length} bytes, more than {MOST_PROFILE_BYTES}"
            ),

            Self::NotAProfile(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NotRead(error) => Some(error),
            Self::NotAFile | Self::TooLarge { .. } | Self::NotAProfile(_) => None,
        }
    }
}
