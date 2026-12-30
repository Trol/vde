mod awake;
mod error;
mod files;
mod leave;
mod service;
mod sharing;
mod shots;
mod shown;
mod surroundings;
mod wall;
mod wishes;

use std::process::ExitCode;

use zbus::{block_on, connection::Builder};

use crate::error::Result;

fn main() -> ExitCode {
    vde_core::outcome("vde-portal", done())
}

fn done() -> Result<()> {
    let (bus, wishes) = service::offered(Builder::session())?;

    if let Err(error) = block_on(surroundings::told_to_what_the_bus_starts(&bus)) {
        eprintln!("vde-portal: what the bus starts does not know this display: {error}");
    }

    block_on(service::shows_files(&bus))?;
    block_on(service::keeps_awake(&bus))?;
    service::tells_of_changes(&bus, &wishes)
}
