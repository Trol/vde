mod door;
mod error;
mod parts;

use std::process::ExitCode;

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

    match Supervisor::new(parts)?.run()? {
        Ended::Asked | Ended::LoggedOut => Ok(()),
        Ended::GaveUp { part } => Err(Error::GaveUp { part }),
    }
}
