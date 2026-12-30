mod doctor;
mod error;
mod screen;
mod serve;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::error::Result;

#[derive(Debug, Parser)]
#[command(about = "The Wayland compositor of VDE")]
struct Arguments {
    #[command(subcommand)]
    task: Task,
}

#[derive(Clone, Copy, Debug, Subcommand)]
enum Task {
    #[command(about = "Serve the Wayland socket given as standard input, as vde-session does")]
    Serve,
    #[command(about = "Say what this machine offers the desktop")]
    Doctor,
}

fn main() -> ExitCode {
    vde_core::outcome("vde-compositor", done(Arguments::parse().task))
}

fn done(task: Task) -> Result<()> {
    match task {
        Task::Serve => serve::served(),
        Task::Doctor => doctor::report(),
    }
}
