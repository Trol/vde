use std::{io, process::ExitCode};

fn main() -> ExitCode {
    vde_core::outcome("vde-helper", vde_work::serve(io::stdin(), io::stdout()))
}
