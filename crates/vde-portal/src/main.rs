mod error;
mod files;
mod service;
mod surroundings;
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

    service::tells_of_changes(&bus, &wishes)
}
