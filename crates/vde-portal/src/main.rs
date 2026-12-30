mod awake;
mod error;
mod files;
mod keys;
mod leave;
mod looks;
mod service;
mod sharing;
mod shots;
mod shown;
mod surroundings;
mod wall;
mod wishes;

use std::{process::ExitCode, sync::Arc};

use vde_config::Settings;
use zbus::{block_on, connection::Builder};

use crate::{error::Result, keys::Keys, looks::Looks};

fn main() -> ExitCode {
    vde_core::outcome("vde-portal", done())
}

fn done() -> Result<()> {
    let mut looks = Looks::here();

    service::dresses_others(&mut looks, &Settings::load().unwrap_or_default());

    let keys = Arc::<Keys>::default();
    let (bus, wishes) = service::offered(Builder::session(), &keys)?;

    if let Err(error) = block_on(surroundings::told_to_what_the_bus_starts(&bus)) {
        eprintln!("vde-portal: what the bus starts does not know this display: {error}");
    }

    block_on(service::shows_files(&bus))?;
    block_on(service::keeps_awake(&bus))?;
    service::tells_of_changes(&bus, &wishes, &keys, looks)
}
