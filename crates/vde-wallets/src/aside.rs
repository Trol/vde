use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read as _, Write as _},
    os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU32, Ordering},
};

use crate::error::{Error, Result};

const LONGEST: u64 = 32 * 1024 * 1024;

#[derive(Debug)]
pub struct Aside {
    folder: PathBuf,
}

impl Aside {
    pub fn within(folder: &Path) -> Result<Self> {
        const ONLY_THE_OWNER: u32 = 0o700;
        static NEXT: AtomicU32 = AtomicU32::new(0);

        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = folder.join(format!("vde-wallet-{}-{next}", process::id()));

        match DirBuilder::new().mode(ONLY_THE_OWNER).create(&folder) {
            Ok(()) => Ok(Self { folder }),
            Err(source) => Err(Error::NotCopied { folder, source }),
        }
    }

    pub fn takes(&self, from: &Path, name: &str) -> Result<PathBuf> {
        const ONLY_THE_OWNER: u32 = 0o600;

        let bytes = read_whole(from)?;
        let to = self.folder.join(name);

        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(ONLY_THE_OWNER)
            .open(&to)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|source| Error::NotCopied {
                folder: self.folder.clone(),
                source,
            })?;
        Ok(to)
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.folder) {
            eprintln!(
                "vde-wallets: the copy in {} was not removed: {error}",
                self.folder.display()
            );
        }
    }
}

pub fn read_whole(from: &Path) -> Result<Vec<u8>> {
    let not_read = |source: io::Error| Error::NotRead {
        path: from.to_path_buf(),
        source,
    };
    let file = File::open(from).map_err(not_read)?;

    let kind = file.metadata().map_err(not_read)?;

    if !kind.is_file() {
        return Err(not_read(io::ErrorKind::InvalidInput.into()));
    }

    let mut bytes = Vec::new();

    file.take(LONGEST + 1)
        .read_to_end(&mut bytes)
        .map_err(not_read)?;

    if bytes.len() as u64 > LONGEST {
        return Err(Error::TooLong {
            path: from.to_path_buf(),
        });
    }

    Ok(bytes)
}
