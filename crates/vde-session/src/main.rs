mod door;
mod error;
mod parts;

use std::process::{Command, ExitCode, Stdio};

use vde_supervisor::{Ended, Supervisor};

use crate::{
    door::Door,
    error::{Error, Result},
};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    vde_core::outcome("vde-session", done())
}

fn done() -> Result<()> {
    let door = Door::opened(&door::runtime_folder()?)?;
    let parts = parts::all(&door)?;

    tracing::info!(display = door.name(), "the session begins");

    let ended = Supervisor::new(parts)?.run();

    what_belongs_to_it_ends();

    match ended? {
        Ended::Asked | Ended::LoggedOut => Ok(()),
        Ended::GaveUp { part } => Err(Error::GaveUp { part }),
    }
}

fn what_belongs_to_it_ends() {
    let _ = Command::new("systemctl")
        .args(["--user", "--no-block", "stop", "vde-session.target"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
