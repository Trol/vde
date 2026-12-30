mod about;
mod bin;
mod copying;
mod doing;
mod error;
mod files;
mod folder;
mod menus;
mod pictures;
mod places;
mod plugged;
#[cfg(test)]
mod scratch;
mod seen;
mod view;
mod watch;
mod words;
mod work;

use std::{env, path::PathBuf, process::ExitCode};

use crate::{
    error::{Error, Result},
    files::Files,
};

fn main() -> ExitCode {
    vde_core::outcome("vde-files", done())
}

fn done() -> Result<()> {
    let said = env::args_os().nth(1).map(|said| {
        said.to_str()
            .and_then(vde_toolkit::wayland::path_of)
            .unwrap_or_else(|| PathBuf::from(said))
    });
    let path = said.or_else(env::home_dir).ok_or(Error::NoHome)?;
    let path = std::path::absolute(&path).unwrap_or(path);

    Ok(vde_toolkit::run(Files::new(path))?)
}
