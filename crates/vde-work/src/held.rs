use std::{
    fs::{self, File, Metadata, Permissions},
    io,
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

use rustix::fs::{AtFlags, CWD, Gid, Mode, OFlags, ResolveFlags, Uid, chownat, openat2};

pub struct Held(File);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    WhoeverCopies,
    AsBefore,
    These { person: u32, group: u32 },
}

impl Held {
    pub fn new(path: &Path) -> io::Result<Self> {
        opened(path, OFlags::PATH | OFlags::NOFOLLOW).map(Self)
    }

    pub fn from(file: &File) -> io::Result<Self> {
        file.try_clone().map(Self)
    }

    pub fn about(&self) -> io::Result<Metadata> {
        self.0.metadata()
    }

    pub fn give(&self, person: Option<u32>, group: Option<u32>) -> io::Result<()> {
        chownat(
            &self.0,
            "",
            person.map(Uid::from_raw),
            group.map(Gid::from_raw),
            AtFlags::EMPTY_PATH,
        )?;
        Ok(())
    }

    pub fn allow(&self, mode: u32) -> io::Result<()> {
        fs::set_permissions(reached(&self.0), Permissions::from_mode(mode))
    }

    pub fn entries(&self) -> io::Result<fs::ReadDir> {
        fs::read_dir(reached(&self.0))
    }
}

impl Owner {
    pub fn takes(self, path: &Path, before: &Metadata) -> io::Result<()> {
        let (person, group) = match self {
            Self::WhoeverCopies => return Ok(()),
            Self::AsBefore => (before.uid(), before.gid()),
            Self::These { person, group } => (person, group),
        };
        let held = Held::new(path)?;

        held.give(Some(person), Some(group))?;

        if self == Self::AsBefore && !before.is_symlink() {
            held.allow(before.permissions().mode())?;
        }

        Ok(())
    }
}

pub fn opened(path: &Path, flags: OFlags) -> io::Result<File> {
    const ONLY_THEIRS: Mode = Mode::RUSR.union(Mode::WUSR);

    let mode = if flags.contains(OFlags::CREATE) {
        ONLY_THEIRS
    } else {
        Mode::empty()
    };
    let opened = openat2(
        CWD,
        path,
        flags | OFlags::CLOEXEC,
        mode,
        ResolveFlags::NO_SYMLINKS,
    )?;

    Ok(opened.into())
}

pub fn without_links_above(path: &Path) -> io::Result<PathBuf> {
    match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) => Ok(fs::canonicalize(folder)?.join(name)),
        _ => fs::canonicalize(path),
    }
}

fn reached(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    use rustix::fs::OFlags;

    use super::{Held, opened, without_links_above};
    use crate::scratch::Scratch;

    #[test]
    fn nothing_is_reached_through_a_link_that_was_put_in_the_way() {
        let scratch = Scratch::new("held");
        let kept = fs::canonicalize(scratch.at(".")).unwrap();

        fs::create_dir(kept.join("secret")).unwrap();
        fs::write(kept.join("secret/a.txt"), "a").unwrap();
        fs::set_permissions(kept.join("secret/a.txt"), fs::Permissions::from_mode(0o600)).unwrap();
        symlink("secret", kept.join("folder")).unwrap();
        symlink("secret/a.txt", kept.join("file")).unwrap();

        assert!(opened(&kept.join("folder/a.txt"), OFlags::RDONLY).is_err());
        assert!(opened(&kept.join("file"), OFlags::RDONLY).is_err());
        assert!(opened(&kept.join("secret/a.txt"), OFlags::RDONLY).is_ok());

        let link = Held::new(&kept.join("file")).unwrap();

        assert!(link.about().unwrap().is_symlink());
        assert!(link.allow(0o777).is_err());

        let file = Held::new(&without_links_above(&kept.join("folder/a.txt")).unwrap()).unwrap();

        file.allow(0o640).unwrap();

        assert_eq!(file.about().unwrap().permissions().mode() & 0o777, 0o640);
    }
}
