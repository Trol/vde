mod catalogue;
mod error;
mod written;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use crate::written::{Reach, Told, module};
pub use crate::{
    catalogue::{Catalogue, Uses},
    error::{Error, Result},
};

pub const FOLDER: &str = "lang";
pub const SOURCE: &str = "en";
const ENDING: &str = "ftl";
const WRITTEN: &str = "words.rs";

pub fn written_for_this_crate() -> ExitCode {
    written(Reach::Crate)
}

pub fn written_for_all() -> ExitCode {
    written(Reach::All)
}

fn written(reach: Reach) -> ExitCode {
    println!("cargo:rerun-if-changed={FOLDER}");
    println!("cargo:rerun-if-changed=build.rs");

    match write(reach) {
        Ok(()) => ExitCode::SUCCESS,

        Err(error) => {
            println!("cargo:error={error}");
            ExitCode::FAILURE
        }
    }
}

fn write(reach: Reach) -> Result<()> {
    let folder = Path::new(FOLDER);
    let told = catalogues_in(folder)?
        .into_iter()
        .map(|(language, catalogue)| Told {
            language,
            catalogue,
        })
        .collect::<Vec<_>>();
    let to = env::var_os("OUT_DIR")
        .map(PathBuf::from)
        .ok_or(Error::NowhereToWrite)?
        .join(WRITTEN);

    let module = module(&told, reach)?;

    fs::write(&to, module).map_err(|source| Error::Write { path: to, source })
}

pub fn catalogues_in(folder: &Path) -> Result<Vec<(String, Catalogue)>> {
    let unread = |source| Error::Read {
        path: folder.to_path_buf(),
        source,
    };
    let mut paths = fs::read_dir(folder)
        .map_err(unread)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(unread)?;

    paths.retain(|path| path.extension().is_some_and(|ending| ending == ENDING));
    paths.sort();

    let mut found = Vec::new();

    for path in paths {
        let language = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = fs::read_to_string(&path).map_err(|source| Error::Read {
            path: path.clone(),
            source,
        })?;

        found.push((language, Catalogue::read(&path, &text)?));
    }

    if let Some(source) = found.iter().position(|(language, _)| language == SOURCE) {
        found[..=source].rotate_right(1);
        Ok(found)
    } else {
        Err(Error::NoSource {
            folder: folder.to_path_buf(),
        })
    }
}
