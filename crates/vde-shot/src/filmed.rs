use std::{
    env, fs,
    io::Read,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use vde_core::{Rect, address_of, door_of_the_film};
use vde_toolkit::config::Films;
use vde_words::common;
use zbus::block_on;

use crate::{
    error::{Error, Result},
    kept::{self, Note, OPENS, SHOWS},
    words,
};

const SEEN: &str = "--seen";

#[derive(Debug)]
pub enum Filmed {
    Part(String, Rect),
    Window(String),
}

pub fn ends() -> bool {
    door_of_the_film().is_some_and(|door| UnixStream::connect(door).is_ok())
}

pub fn begins(what: &Filmed, films: &Films, seen: Option<&Path>) -> Result<()> {
    let folder = vde_programs::own_folder("XDG_VIDEOS_DIR", "Videos")
        .ok_or(Error::NoHome)?
        .join("Screencasts");
    let not_kept = |source| Error::NotKept {
        path: folder.clone(),
        source,
    };

    fs::create_dir_all(&folder).map_err(not_kept)?;

    let path = kept::unused(&folder, &kept::name_now(""), "mp4");
    let this = env::current_exe().map_err(not_kept)?;
    let mut camera = Command::new(this.with_file_name("vde-film"));

    match what {
        Filmed::Window(window) => {
            camera.arg("window").arg(window).arg(&path);
        }

        Filmed::Part(screen, Rect { origin, size }) => {
            camera.arg("screen").arg(screen).arg(&path).arg("--part");
            camera.args(
                [origin.x, origin.y, size.width, size.height].map(|number| number.to_string()),
            );
        }
    }

    for (is_wanted, said) in [
        (films.shows_the_pointer, "--pointer"),
        (films.has_the_sound, "--sound"),
        (films.has_the_microphone, "--microphone"),
    ] {
        if is_wanted {
            camera.arg(said);
        }
    }

    camera.arg("--then").arg(this).arg(crate::FILMED);

    if let Some(seen) = seen {
        camera.arg(SEEN).arg(seen);
    }

    let mut camera = camera
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(not_kept)?;

    let began = camera
        .stdout
        .take()
        .is_some_and(|mut says| says.read_exact(&mut [0; 1]).is_ok());

    if began {
        return Ok(());
    }

    tell(&Note {
        title: words::nothing_filmed(),
        about: words::nothing_filmed_about().to_owned(),
        picture: None,
        actions: Vec::new(),
    });
    Err(Error::NotFilmed)
}

pub fn offered(mut said: impl Iterator<Item = std::ffi::OsString>) -> Result<()> {
    let first = said.next().ok_or(Error::NothingChosen)?;
    let (seen, path) = if first == SEEN {
        (said.next().map(PathBuf::from), said.next())
    } else {
        (None, Some(first))
    };
    let path = path.map(PathBuf::from).ok_or(Error::NothingChosen)?;

    let note = Note {
        title: words::film_saved(),
        about: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        picture: seen.as_deref(),
        actions: vec![
            (OPENS, common::open()),
            (SHOWS, words::show_in_its_folder()),
        ],
    };

    if let Err(error) = block_on(kept::told_and_heard(&note, |action| {
        if action == SHOWS {
            kept::show_in_its_folder(&path);
        } else {
            kept::open_with_its_program(&path, "video/mp4");
        }
    })) {
        eprintln!(
            "vde-shot: nobody was told of {}: {error}",
            address_of(&path)
        );
    }

    Ok(())
}

fn tell(note: &Note<'_>) {
    if let Err(error) = block_on(kept::told(note)) {
        eprintln!("vde-shot: nobody was told that nothing is filmed: {error}");
    }
}
