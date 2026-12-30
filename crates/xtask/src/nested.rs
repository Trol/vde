use std::{
    env, fs, io,
    os::unix::{fs::DirBuilderExt, net::UnixStream},
    path::{Path, PathBuf},
    process::{self, Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use xtask::{Error, Result};

use crate::{
    pack::PROGRAMS,
    run::{self, lay_the_pointers},
    task::BUILD,
    vm::{programs, settings},
};

const COMPOSITOR: &str = "vde-compositor";
const USUALLY_IN: &str = "/run/user";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Wished {
    size: Option<String>,
    screens: Option<String>,
    stretches: bool,
    is_at_home: bool,
    program: Vec<String>,
}

struct Folder(PathBuf);

struct Running(Child);

impl Wished {
    fn said(words: &[String]) -> Result<Self> {
        let mut wished = Self::default();
        let mut words = words.iter();

        while let Some(word) = words.next() {
            let mut value = || {
                words
                    .next()
                    .cloned()
                    .ok_or_else(|| Error::NothingSaid { word: word.clone() })
            };

            match word.as_str() {
                "--size" => wished.size = Some(value()?),
                "--screens" => wished.screens = Some(value()?),
                "--stretches" => wished.stretches = true,
                "--at-home" => wished.is_at_home = true,

                _ if word.starts_with("--") => {
                    return Err(Error::UnknownWish { word: word.clone() });
                }

                _ => {
                    wished.program = std::iter::once(word).chain(words).cloned().collect();
                    break;
                }
            }
        }

        Ok(wished)
    }
}

impl Folder {
    fn new() -> Result<Self> {
        const ONLY_THE_OWNER: u32 = 0o700;

        let folder = env::var_os("XDG_RUNTIME_DIR")
            .map_or_else(env::temp_dir, PathBuf::from)
            .join(format!("vde-nested-{}", process::id()));

        for place in ["", "run", "home", "home/.config/vde"] {
            let path = folder.join(place);

            fs::DirBuilder::new()
                .recursive(true)
                .mode(ONLY_THE_OWNER)
                .create(&path)
                .map_err(|source| Error::Write { path, source })?;
        }

        Ok(Self(folder))
    }

    fn run(&self) -> PathBuf {
        self.0.join("run")
    }

    fn command(&self, program: &Path, wished: &Wished) -> Command {
        const OF_THE_DESKTOP_AROUND: [&str; 14] = [
            "DISPLAY",
            "PIPEWIRE_REMOTE",
            "PULSE_SERVER",
            "QT_QPA_PLATFORMTHEME",
            "WAYLAND_SOCKET",
            "XAUTHORITY",
            "XDG_ACTIVATION_TOKEN",
            "XDG_CACHE_HOME",
            "XDG_CURRENT_DESKTOP",
            "XDG_DATA_HOME",
            "XDG_SEAT",
            "XDG_SESSION_ID",
            "XDG_STATE_HOME",
            "XDG_VTNR",
        ];

        let mut command = Command::new(program);
        let run = self.run();

        for name in OF_THE_DESKTOP_AROUND {
            command.env_remove(name);
        }

        command
            .env("XDG_SESSION_TYPE", "wayland")
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}/bus", run.display()),
            )
            .env(
                "DBUS_SYSTEM_BUS_ADDRESS",
                format!("unix:path={}/no-system-bus", run.display()),
            )
            .env("XDG_RUNTIME_DIR", run)
            .stdin(Stdio::null());

        if !wished.is_at_home {
            let home = self.0.join("home");

            command
                .env_remove("XDG_CONFIG_HOME")
                .env("HOME", &home)
                .env("XDG_CONFIG_DIRS", self.0.join("nothing-begins-by-itself"))
                .current_dir(home);
        }

        command
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn shown(words: &[String]) -> Result<()> {
    let wished = Wished::said(words)?;
    let around = desktop_around().ok_or(Error::NoDesktop)?;
    let built = programs()?;
    let beside = built.join("nested");

    copied(&built.join(COMPOSITOR), &beside)?;
    run::all(&[BUILD])?;

    for program in PROGRAMS.iter().filter(|program| **program != COMPOSITOR) {
        copied(&built.join(program), &beside)?;
    }

    lay_the_pointers(&built, &beside.join("share/icons"))?;

    let folder = Folder::new()?;

    if let Some(settings) = settings().filter(|_| !wished.is_at_home) {
        let path = folder.0.join("home/.config/vde/settings.toml");

        fs::copy(settings, &path).map_err(|source| Error::Write { path, source })?;
    }

    println!("== a window with VDE in it");
    println!("   Ctrl+Alt+Backspace or closing the window ends it.");

    let _bus = bus_in(&folder, &wished)?;
    let mut session = folder.command(&beside.join("vde-session"), &wished);

    session.env("WAYLAND_DISPLAY", around);

    if let Some(size) = &wished.size {
        session.env("VDE_WINDOW_SIZE", size);
    }

    if let Some(screens) = &wished.screens {
        session.env("VDE_WINDOWS", screens);
    }

    if wished.stretches {
        session.env("VDE_WINDOW_STRETCHES", "1");
    }

    let mut session = started(session, "vde-session")?;
    let _program = opened_in(&folder, &wished, &beside)?;
    let status = session.0.wait().map_err(|source| Error::Spawn {
        program: "vde-session",
        source,
    })?;

    if status.success() {
        Ok(())
    } else {
        Err(Error::StepFailed {
            step: "session",
            code: status.code(),
        })
    }
}

fn desktop_around() -> Option<PathBuf> {
    let name = env::var_os("WAYLAND_DISPLAY").filter(|name| !name.is_empty())?;
    let folder = env::var_os("XDG_RUNTIME_DIR").map_or_else(|| USUALLY_IN.into(), PathBuf::from);

    Some(folder.join(name))
}

fn copied(program: &Path, into: &Path) -> Result<()> {
    let path = into.join(program.file_name().unwrap_or_default());
    let failed = |source| Error::Write {
        path: path.clone(),
        source,
    };

    fs::create_dir_all(into).map_err(failed)?;

    match fs::remove_file(&path) {
        Err(source) if source.kind() != io::ErrorKind::NotFound => return Err(failed(source)),
        _ => {}
    }

    fs::copy(program, &path).map_err(failed)?;
    Ok(())
}

fn bus_in(folder: &Folder, wished: &Wished) -> Result<Running> {
    let mut bus = folder.command(Path::new("dbus-daemon"), wished);
    let socket = folder.run().join("bus");

    bus.args(["--session", "--nofork", "--nopidfile"])
        .arg(format!("--address=unix:path={}", socket.display()));

    let running = started(bus, "dbus-daemon")?;

    waited_for(&socket, "dbus-daemon")?;
    Ok(running)
}

fn opened_in(folder: &Folder, wished: &Wished, beside: &Path) -> Result<Option<Running>> {
    const DOOR: &str = "wayland-0";

    let Some((name, words)) = wished.program.split_first() else {
        return Ok(None);
    };

    waited_for(&folder.run().join(DOOR), "vde-session")?;

    let ours = beside.join(name);
    let program = if ours.is_file() {
        &ours
    } else {
        Path::new(name)
    };
    let mut command = folder.command(program, wished);

    command.env("WAYLAND_DISPLAY", DOOR).args(words);
    started(command, "the program").map(Some)
}

fn waited_for(socket: &Path, program: &'static str) -> Result<()> {
    const PATIENCE: Duration = Duration::from_secs(5);

    let until = Instant::now() + PATIENCE;

    while UnixStream::connect(socket).is_err() {
        if Instant::now() > until {
            return Err(Error::Spawn {
                program,
                source: io::ErrorKind::TimedOut.into(),
            });
        }

        thread::sleep(Duration::from_millis(10));
    }

    Ok(())
}

fn started(mut command: Command, program: &'static str) -> Result<Running> {
    command
        .spawn()
        .map(Running)
        .map_err(|source| Error::Spawn { program, source })
}

#[cfg(test)]
mod tests {
    use xtask::Error;

    use super::Wished;

    fn said(line: &str) -> xtask::Result<Wished> {
        let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();

        Wished::said(&words)
    }

    #[test]
    fn what_is_wished_of_the_window_comes_before_the_program_whose_words_are_its_own() {
        assert_eq!(
            said("--size 1920x1080 --screens 2 --stretches foot --size 3").unwrap(),
            Wished {
                size: Some("1920x1080".to_owned()),
                screens: Some("2".to_owned()),
                stretches: true,
                is_at_home: false,
                program: ["foot", "--size", "3"].map(str::to_owned).to_vec(),
            }
        );
        assert_eq!(said("").unwrap(), Wished::default());
    }

    #[test]
    fn a_wish_that_is_unknown_or_says_too_little_is_refused() {
        assert!(matches!(said("--sizes 3"), Err(Error::UnknownWish { .. })));
        assert!(matches!(said("--size"), Err(Error::NothingSaid { .. })));
    }
}
