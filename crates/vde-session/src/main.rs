mod door;
mod error;
mod parts;
mod x11_door;

use std::{
    env,
    process::{Command, ExitCode, Stdio},
    thread,
    time::Duration,
};

use vde_supervisor::{Ended, Supervisor};

use crate::{
    door::Door,
    error::{Error, Result},
    x11_door::X11Door,
};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    vde_core::outcome("vde-session", done())
}

fn done() -> Result<()> {
    const SHOWS_THE_LOGIN_SCREEN: &str = "--greeter";

    let door = Door::opened(&door::runtime_folder()?)?;

    if env::args().nth(1).as_deref() == Some(SHOWS_THE_LOGIN_SCREEN) {
        door.begins_locked()?;

        return outcome_of(Supervisor::new(parts::of_the_login_screen(&door)?)?.run()?);
    }

    let x11 = X11Door::opened()
        .inspect_err(|error| {
            tracing::warn!(
                error = error as &dyn std::error::Error,
                "programs that speak X11 do not open"
            );
        })
        .ok();

    let parts = parts::all(&door, x11.as_ref())?;

    tracing::info!(display = door.name(), "the session begins");

    let ended = Supervisor::new(parts)?.run();
    let is_locked = door.is_locked();

    what_belongs_to_it_ends();

    if is_locked && was_begun_from_a_shell() {
        the_login_ends();
    }

    outcome_of(ended?)
}

fn outcome_of(ended: Ended) -> Result<()> {
    match ended {
        Ended::Asked | Ended::LoggedOut => Ok(()),
        Ended::GaveUp { part } => Err(Error::GaveUp { part }),
    }
}

fn was_begun_from_a_shell() -> bool {
    env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "tty")
}

fn the_login_ends() {
    const UNTIL_IT_IS_GONE: Duration = Duration::from_secs(5);

    let session = env::var("XDG_SESSION_ID").unwrap_or_default();
    let is_ended = Command::new("loginctl")
        .args(["terminate-session", &session])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());

    if is_ended {
        thread::sleep(UNTIL_IT_IS_GONE);
    } else {
        tracing::error!("the session was locked and its login does not end, so nobody gets in");

        loop {
            thread::park();
        }
    }
}

fn what_belongs_to_it_ends() {
    let _ = Command::new("systemctl")
        .args(["--user", "--no-block", "stop", "vde-session.target"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
