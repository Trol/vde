mod error;

use std::process::ExitCode;

use crate::error::{Error, Result};

fn main() -> ExitCode {
    vde_core::outcome("vde-dm", done())
}

fn done() -> Result<()> {
    if !rustix::process::geteuid().is_root() {
        return Err(Error::NotRoot);
    }

    Err(Error::NoAuthenticatorYet)
}
