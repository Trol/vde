use std::{error::Error, process::ExitCode};

pub fn outcome<E: Error>(program: &str, done: Result<(), E>) -> ExitCode {
    let Err(error) = done else {
        return ExitCode::SUCCESS;
    };

    eprintln!("{program}: {error}");

    let mut cause = error.source();

    while let Some(below) = cause {
        eprintln!("  because {below}");
        cause = below.source();
    }

    ExitCode::FAILURE
}
