mod scope;

use std::{
    env,
    os::unix::process::CommandExt,
    process::{Command, ExitCode},
    sync::mpsc,
    thread,
    time::Duration,
};

fn main() -> ExitCode {
    const PATIENCE: Duration = Duration::from_millis(500);

    let mut words = env::args_os().skip(1);

    let (Some(id), Some(program)) = (words.next(), words.next()) else {
        eprintln!("vde-begin: it takes the name of an application and its command");
        return ExitCode::FAILURE;
    };

    let id = id.to_string_lossy().into_owned();
    let (says, heard) = mpsc::channel();

    thread::spawn(move || says.send(scope::moved_into_one_of(&id)));

    if let Ok(Err(error)) = heard.recv_timeout(PATIENCE) {
        eprintln!("vde-begin: this program gets no scope of its own: {error}");
    }

    let error = Command::new(&program).args(words).exec();

    eprintln!("vde-begin: {}: {error}", program.display());
    ExitCode::FAILURE
}
