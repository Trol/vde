mod admin;
mod choosing;
mod doing;
mod error;
mod files;
mod menus;
mod pictures;
mod places;
mod plugged;
mod seen;
mod shares;
mod view;
mod watch;
mod words;

use std::{env, io, path::PathBuf, process::ExitCode};

use vde_work::Choosing;

use crate::{
    error::{Error, Result},
    files::Files,
};

fn main() -> ExitCode {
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

    let said = said.map(|said| {
        said.to_str()
            .and_then(vde_core::path_of)
            .unwrap_or_else(|| PathBuf::from(said))
    });
    let path = said.or_else(env::home_dir).ok_or(Error::NoHome)?;
    let path = std::path::absolute(&path).unwrap_or(path);

    Ok(vde_toolkit::run(Files::new(path))?)
}
