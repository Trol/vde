mod drawn;
mod error;
mod faces;
mod written;

use std::{
    env, fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::ExitCode,
    thread,
};

use crate::{
    error::{Error, Result},
    faces::{FACES, Face},
};

const ABOUT: &str = "index.theme";

fn main() -> ExitCode {
    vde_core::outcome("vde-pointers", done())
}

fn done() -> Result<()> {
    let folder = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or(Error::NoFolder)?;

    if is_older_than_this_program(&folder.join(ABOUT)) {
        lay_into(&folder)
    } else {
        Ok(())
    }
}

fn is_older_than_this_program(file: &Path) -> bool {
    let changed = |path: &Path| fs::metadata(path).and_then(|told| told.modified()).ok();
    let own = env::current_exe().ok().and_then(|own| changed(&own));

    changed(file).zip(own).is_none_or(|(file, own)| file < own)
}

fn lay_into(folder: &Path) -> Result<()> {
    const SAYS: &str = "[Icon Theme]\nName=VDE\nComment=The pointers of VDE\n";

    let pointers = folder.join("cursors");

    fs::create_dir_all(&pointers).map_err(|source| Error::Write {
        path: pointers.clone(),
        source,
    })?;

    thread::scope(|scope| {
        let drawing: Vec<_> = FACES
            .iter()
            .map(|face| scope.spawn(|| lay_a_face(face, &pointers)))
            .collect();

        drawing
            .into_iter()
            .try_for_each(|face| face.join().expect("a pointer is drawn"))
    })?;

    write(&folder.join(ABOUT), SAYS.as_bytes())
}

fn lay_a_face(face: &Face, folder: &Path) -> Result<()> {
    write(&folder.join(face.name), &written::file_of(&face.steps()?))?;

    for name in face.also {
        let path = folder.join(name);
        let linked = match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => symlink(face.name, &path),
        };

        linked.map_err(|source| Error::Write { path, source })?;
    }

    Ok(())
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::write(path, bytes).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crate::faces::FACES;

    #[test]
    fn no_name_is_given_to_two_pointers() {
        let mut known = HashSet::new();

        for name in FACES
            .iter()
            .flat_map(|face| face.also.iter().chain([&face.name]))
        {
            assert!(known.insert(*name), "{name}");
        }
    }
}
