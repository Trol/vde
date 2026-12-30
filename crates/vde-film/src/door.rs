use std::{
    fs, io,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::{UnixListener, UnixStream},
    },
    path::PathBuf,
};

use crate::error::{Error, Result};

pub struct Door {
    listener: UnixListener,
    at: PathBuf,
}

impl Door {
    pub fn open() -> Result<Self> {
        Self::at(vde_core::door_of_the_film().ok_or(Error::NoRuntimeFolder)?)
    }

    fn at(at: PathBuf) -> Result<Self> {
        let not_written = |source: io::Error| Error::NotWritten {
            path: at.clone(),
            source,
        };

        if UnixStream::connect(&at).is_ok() {
            return Err(Error::FilmsAlready);
        }

        let _ = fs::remove_file(&at);

        let listener = UnixListener::bind(&at).map_err(not_written)?;

        Ok(Self { listener, at })
    }
}

impl AsFd for Door {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.listener.as_fd()
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.at);
    }
}
