mod admin;
mod apart;
mod choosing;
mod counts;
mod doing;
mod drive;
mod error;
mod facts;
mod files;
mod finding;
mod keeper;
mod media;
mod menus;
mod orders;
mod pictures;
mod places;
mod plugged;
mod properties;
mod seen;
mod shares;
mod sizes;
mod telling;
mod view;
mod words;

use std::{env, ffi::OsString, io, path::PathBuf, process::ExitCode};

use vde_work::Choosing;

use crate::{
    error::{Error, Result},
    files::Files,
};

fn main() -> ExitCode {
    vde_toolkit::config::speak();
    vde_core::outcome("vde-files", done())
}

fn done() -> Result<()> {
    let said = env::args_os().nth(1);

    if said
        .as_deref()
        .is_some_and(|said| said == Choosing::ASKED_BY)
    {
        let asked =
            Choosing::heard(io::stdin().lock()).map_err(|source| Error::NotAsked { source })?;

        return Ok(vde_toolkit::run(Files::choosing(asked))?);
    }

    let tells_about = said.as_deref().is_some_and(|said| said == "--about");

    if tells_about || said.as_deref().is_some_and(|said| said == "--show") {
        let paths: Vec<PathBuf> = env::args_os().skip(2).map(path_said).collect();

        return Ok(vde_toolkit::run(Files::showing(&paths, tells_about))?);
    }

    let said = said.map(path_said);
    let path = said.or_else(env::home_dir).ok_or(Error::NoHome)?;

    Ok(vde_toolkit::run(Files::new(path))?)
}

fn path_said(said: OsString) -> PathBuf {
    let path = said
        .to_str()
        .and_then(vde_core::path_of)
        .unwrap_or_else(|| PathBuf::from(&said));

    std::path::absolute(&path).unwrap_or(path)
}
