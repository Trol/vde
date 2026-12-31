use std::{
    env,
    path::Path,
    process::{Command, Stdio},
    thread,
};

use crate::error::{Error, Result};

pub const FILES: &str = "vde-files";
pub const MARKS: &str = "vde-shot";

pub fn start(program: &'static str, how: &str, path: &Path) -> Result<()> {
    let failed = |source| Error::NotStarted { program, source };
    let beside = env::current_exe().map_err(failed)?.with_file_name(program);

    let mut begun = Command::new(beside)
        .arg(how)
        .arg(path)
        .envs(vde_toolkit::said_to_a_new_program())
        .stdin(Stdio::null())
        .spawn()
        .map_err(failed)?;

    thread::spawn(move || begun.wait());
    Ok(())
}
