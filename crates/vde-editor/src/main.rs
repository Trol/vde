mod app;
mod disk;
mod error;
mod keeper;
mod kept;
mod recent;
mod remembered;
mod seeker;
mod view;
mod words;

use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};

use crate::{app::Editor, error::Result};

fn main() -> ExitCode {
    vde_toolkit::config::speak();
    vde_core::outcome("vde-editor", done())
}

fn done() -> Result<()> {
    let paths = env::args_os().skip(1).map(path_said).collect();

    Ok(vde_toolkit::run(Editor::opening(paths))?)
}

fn path_said(said: OsString) -> PathBuf {
    let path = said
        .to_str()
        .and_then(vde_core::path_of)
        .unwrap_or_else(|| PathBuf::from(&said));

    std::path::absolute(&path).unwrap_or(path)
}
