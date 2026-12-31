mod crop;
mod cropping;
mod error;
mod facts;
mod folder;
mod loading;
mod playing;
mod programs;
#[cfg(test)]
mod scratch;
mod squares;
mod thumbs;
mod turning;
mod viewer;
mod words;

use std::{
    env,
    path::{self, PathBuf},
    process::ExitCode,
};

use vde_programs::Mimes;
use vde_toolkit::config::Settings;

use crate::{
    error::{Error, Result},
    folder::Order,
    viewer::Viewer,
};

fn main() -> ExitCode {
    if let Some(made) = vde_picture::makes_pictures_small() {
        return made;
    }

    vde_toolkit::config::speak();
    vde_core::outcome("vde-view", done())
}

fn done() -> Result<()> {
    let settings = Settings::load().unwrap_or_default();
    let mimes = Mimes::load();

    let picture = named(&settings, &mimes)?;

    Ok(vde_toolkit::run(Viewer::of(picture, settings, mimes))?)
}

fn named(settings: &Settings, mimes: &Mimes) -> Result<PathBuf> {
    let said = env::args_os().nth(1).ok_or(Error::NoneNamed)?;
    let path = said
        .to_str()
        .and_then(vde_core::path_of)
        .unwrap_or_else(|| PathBuf::from(&said));
    let path = path::absolute(path).map_err(|source| Error::NoFolder { source })?;

    if path.is_dir() {
        folder::first_in(&path, &Order::of_the_person(settings.files.clone()), mimes)
    } else {
        Ok(path)
    }
}
