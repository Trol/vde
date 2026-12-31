use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process,
};

use vde_core::Rect;
use vde_picture::Coding;
use vde_work::{Bin, Done, Going, Work};

use crate::{
    crop::Keeps,
    error::{Error, Result},
    words,
};

#[derive(Clone, Debug)]
pub struct Saved {
    pub path: PathBuf,
    pub before: Option<Vec<Done>>,
}

pub fn saved(path: &Path, part: Rect, coding: Coding, keeps: Keeps, bin: &Bin) -> Result<Saved> {
    let picture =
        vde_picture::cut_out(path, part, coding).map_err(|source| Error::NotCropped { source })?;

    match keeps {
        Keeps::Both => beside(path, &picture).map(|path| Saved { path, before: None }),
        Keeps::TheNewOne => in_place_of(path, &picture, bin),
    }
}

fn beside(path: &Path, picture: &[u8]) -> Result<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = words::name_of_a_part(stem);

    for count in 1_u32.. {
        let numbered = if count == 1 {
            name.clone()
        } else {
            format!("{name} ({count})")
        };
        let mut file_name = std::ffi::OsString::from(numbered);

        if let Some(ending) = path.extension() {
            file_name.push(".");
            file_name.push(ending);
        }

        let copy = path.with_file_name(file_name);

        match written(&copy, picture, path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(source) => return Err(Error::NotWritten { path: copy, source }),
            Ok(()) => return Ok(copy),
        }
    }

    Err(Error::NotWritten {
        path: path.to_path_buf(),
        source: io::ErrorKind::AlreadyExists.into(),
    })
}

fn in_place_of(path: &Path, picture: &[u8], bin: &Bin) -> Result<Saved> {
    let failed = |source| Error::NotWritten {
        path: path.to_path_buf(),
        source,
    };
    let aim = fs::canonicalize(path).map_err(failed)?;
    let part = aim.with_file_name(format!(".vde-crop-{}", process::id()));

    written(&part, picture, &aim).map_err(failed)?;

    let outcome = Work::Bin(vec![aim.clone()]).done_by(bin, &Going::new(|_| {}));

    if let Some(trouble) = outcome.failed.into_iter().next() {
        let _ = fs::remove_file(&part);

        return Err(Error::NotBinned { trouble });
    }

    fs::hard_link(&part, &aim)
        .and_then(|()| fs::remove_file(&part))
        .or_else(|_| fs::rename(&part, &aim))
        .map_err(failed)?;

    Ok(Saved {
        path: path.to_path_buf(),
        before: Some(outcome.done),
    })
}

fn written(path: &Path, picture: &[u8], like: &Path) -> io::Result<()> {
    const ONLY_THE_OWNER: u32 = 0o600;

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(ONLY_THE_OWNER)
        .open(path)?;

    let put = fill(&mut file, picture, like);

    if put.is_err() {
        let _ = fs::remove_file(path);
    }

    put
}

fn fill(file: &mut File, picture: &[u8], like: &Path) -> io::Result<()> {
    file.write_all(picture)?;
    file.set_permissions(fs::metadata(like)?.permissions())?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use vde_core::Rect;
    use vde_picture::Coding;
    use vde_work::{Bin, Going, Work};

    use super::saved;
    use crate::{crop::Keeps, scratch::Scratch};

    fn size_of(path: &std::path::Path) -> Option<(u32, u32)> {
        vde_picture::shot(path).unwrap().size
    }

    #[test]
    fn a_copy_lies_beside_its_picture_and_never_over_another_file() {
        let scratch = Scratch::new("crop-copy");
        let path = scratch.picture("wide.png", (40, 20));
        let bin = Bin::at(scratch.at("bin"));
        let part = Rect::new(5, 5, 10, 8);

        let first = saved(&path, part, Coding::AsStored, Keeps::Both, &bin).unwrap();
        let second = saved(&path, part, Coding::AsStored, Keeps::Both, &bin).unwrap();

        assert_ne!(first.path, second.path);
        assert_eq!(size_of(&first.path), Some((10, 8)));
        assert_eq!(size_of(&second.path), Some((10, 8)));
        assert_eq!(size_of(&path), Some((40, 20)));
    }

    #[test]
    fn a_picture_that_is_replaced_waits_in_the_bin() {
        let scratch = Scratch::new("crop-replace");
        let path = scratch.picture("wide.png", (40, 20));
        let bin = Bin::at(scratch.at("bin"));

        let part = Rect::new(0, 0, 10, 8);

        let done = saved(&path, part, Coding::AsStored, Keeps::TheNewOne, &bin).unwrap();

        assert_eq!(size_of(&path), Some((10, 8)));

        fs::remove_file(&path).unwrap();
        Work::Undo(done.before.unwrap()).done_by(&bin, &Going::new(|_| {}));

        assert_eq!(size_of(&path), Some((40, 20)));
        assert_eq!(
            fs::read_dir(scratch.at(""))
                .unwrap()
                .filter(|entry| entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".vde"))
                .count(),
            0
        );
    }
}
