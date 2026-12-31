use std::{
    fs::File,
    io,
    ops::{Deref, DerefMut},
};

use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, fstat, ftruncate, memfd_create};
use vde_core::{Bytes, Maps};

use crate::{
    error::{Error, Result},
    read::MOST_PIXELS,
};

pub(super) struct Room(File);

pub(super) enum Held {
    Shared(Box<dyn DerefMut<Target = [u8]>>),
    Own(Vec<u8>),
}

impl Room {
    pub(super) fn new() -> io::Result<Self> {
        const MOST: u64 = MOST_PIXELS as u64 * 8;

        let held = memfd_create("a picture", MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING)?;
        let file = File::from(held);

        ftruncate(&file, MOST)?;
        fcntl_add_seals(&file, SealFlags::SHRINK | SealFlags::GROW)?;
        Ok(Self(file))
    }

    pub(super) fn file(&self) -> &File {
        &self.0
    }

    pub(super) fn lent(self, length: usize, maps: &dyn Maps) -> io::Result<Bytes> {
        const BYTES_OF_A_BLOCK: u64 = 512;

        let filled = u64::try_from(fstat(&self.0)?.st_blocks).unwrap_or_default();

        if filled.saturating_mul(BYTES_OF_A_BLOCK) < length as u64 {
            return Err(io::ErrorKind::InvalidData.into());
        }

        fcntl_add_seals(&self.0, SealFlags::WRITE | SealFlags::SEAL)?;
        maps.lent(&self.0, length).map(Bytes::of)
    }
}

impl Held {
    pub(super) fn in_room(room: File, length: usize, maps: &dyn Maps) -> Result<Self> {
        maps.filled(room, length)
            .map(Self::Shared)
            .map_err(|source| Error::NotShared { source })
    }
}

impl Deref for Held {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Shared(shared) => shared,
            Self::Own(own) => own,
        }
    }
}

impl DerefMut for Held {
    fn deref_mut(&mut self) -> &mut [u8] {
        match self {
            Self::Shared(shared) => shared,
            Self::Own(own) => own,
        }
    }
}
