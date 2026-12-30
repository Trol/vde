use std::io;

use rustix::net::sockopt::socket_acceptconn;
use vde_render::Renderer;
use vde_seat::Seat;

use crate::error::{Error, Result};

pub fn served() -> Result<()> {
    if !matches!(socket_acceptconn(io::stdin()), Ok(true)) {
        return Err(Error::NoSocket);
    }

    let _seat = Seat::current()?;
    let _renderer = Renderer::open()?;

    Err(Error::NothingShownYet)
}
