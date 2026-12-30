mod desktops;
mod door;
mod error;
mod keeper;
mod memory;
mod run;

use std::{
    env,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, mpsc::channel},
    thread,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use vde_greet::{DOOR, Ending};
use vde_password::{Checker, People};

use crate::{
    door::{Chosen, Door, Host},
    error::{Error, Result},
    memory::Memory,
    run::{CONSOLE, Run, SCREEN, SESSION},
};

const DRAWS_THE_SCREEN: &str = "vde-greeter";

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    vde_core::outcome("vde-dm", done())
}

fn done() -> Result<()> {
    const REMEMBERS_AT: &str = "/var/lib/vde-dm/last";
    const FIRST_CONSOLE: u32 = 1;

    if !rustix::process::geteuid().is_root() {
        return Err(Error::NotRoot);
    }

    let checker = Checker::found()?;
    let screen = People::here()?
        .named(DRAWS_THE_SCREEN)
        .map(|person| person.number)
        .ok_or(Error::NoAccountForTheScreen {
            name: DRAWS_THE_SCREEN,
        })?;
    let begins = env::current_exe()
        .map_err(|source| Error::Unplaced { source })?
        .with_file_name("vde-session");
    let last = Arc::new(Mutex::new(None));
    let (chosen, choices) = channel();

    Door::opened(
        Path::new(DOOR),
        screen,
        Host {
            memory: Memory::kept_at(PathBuf::from(REMEMBERS_AT)),
            last: Arc::clone(&last),
            chosen,
        },
    )?
    .attended(checker);

    if run::is_open(SESSION) {
        tracing::info!("a session is open already");
        run::wait_for_the_open(SESSION)?;
    }

    run::stop(SCREEN);

    loop {
        let shown = until_somebody_is_in(&begins, || choices.try_recv().ok());

        match shown {
            Ok(chosen) => *last.lock() = Some(lived(&chosen)?),

            Err(error) => {
                run::show_the_console(FIRST_CONSOLE);
                return Err(error);
            }
        }
    }
}

fn until_somebody_is_in(begins: &Path, chosen: impl Fn() -> Option<Chosen>) -> Result<Chosen> {
    const TOO_OFTEN: usize = 5;
    const AT_ONCE: Duration = Duration::from_secs(20);
    const BETWEEN: Duration = Duration::from_millis(300);

    let mut ended_at_once = 0;

    while ended_at_once < TOO_OFTEN {
        let began = Instant::now();

        run::show_the_console(CONSOLE);

        let status = Run::screen(DRAWS_THE_SCREEN, begins)?.ended()?;

        if let Some(chosen) = chosen() {
            return Ok(chosen);
        }

        tracing::warn!(%status, "the login screen ended and is begun again");

        ended_at_once = if began.elapsed() < AT_ONCE {
            ended_at_once + 1
        } else {
            0
        };
        thread::sleep(BETWEEN);
    }

    Err(Error::ScreenGaveUp)
}

fn lived(chosen: &Chosen) -> Result<Ending> {
    const AT_ONCE: Duration = Duration::from_secs(5);

    let Chosen { person, found } = chosen;
    let began = Instant::now();

    run::show_the_console(CONSOLE);
    tracing::info!(desktop = found.desktop.id, "a session begins");

    let status = Run::session(person, found)?.ended()?;

    tracing::info!(%status, "the session ended");

    Ok(Ending {
        user: person.name.clone(),
        desktop: found.desktop.name.clone(),
        ended_at_once: !status.success() && began.elapsed() < AT_ONCE,
    })
}
