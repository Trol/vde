use std::{
    env,
    ffi::OsStr,
    io::{self, Read, Write},
    os::fd::AsFd,
    path::Path,
    process::{Child, ChildStdout, Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
    process::{Resource, Rlimit, setrlimit},
};
use vde_core::{Pixels, Size, covering};

use crate::{
    error::{Error, Result},
    read::{MOST_BYTES, decoded, opened},
    round::in_a_circle,
};

const ASKED: &str = "--make-a-picture-small";
const THIS_PROGRAM: &str = "/proc/self/exe";
const LARGEST_SIDE: u32 = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Round,
    Square,
}

struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        const LOOKS: u32 = 20;
        const LOOKS_EVERY: Duration = Duration::from_millis(5);

        let _ = self.0.kill();

        for _ in 0..LOOKS {
            if !matches!(self.0.try_wait(), Ok(None)) {
                return;
            }

            thread::sleep(LOOKS_EVERY);
        }
    }
}

impl Cut {
    const ALL: [Self; 2] = [Self::Round, Self::Square];

    const fn name(self) -> &'static str {
        match self {
            Self::Round => "round",
            Self::Square => "square",
        }
    }

    fn made_of(self, bytes: &[u8], side: u32) -> Result<Pixels> {
        let small = covering(&decoded(bytes, side)?, square(side));

        Ok(match self {
            Self::Round => in_a_circle(small),
            Self::Square => small,
        })
    }
}

pub fn makes_a_picture_small() -> Option<ExitCode> {
    let mut asked = env::args_os().skip(1);

    if asked.next()? != OsStr::new(ASKED) {
        return None;
    }

    let side = asked
        .next()
        .and_then(|side| side.to_str()?.parse().ok())
        .filter(|side| (1..=LARGEST_SIDE).contains(side));
    let cut = asked
        .next()
        .and_then(|name| Cut::ALL.into_iter().find(|cut| name == cut.name()));

    Some(match side.zip(cut) {
        Some((side, cut)) => vde_core::outcome("a picture made small", made(side, cut)),
        None => ExitCode::FAILURE,
    })
}

fn made(side: u32, cut: Cut) -> Result<()> {
    let asked = || Path::new("/dev/stdin").to_path_buf();

    is_held_back().map_err(|source| Error::NoHelper { source })?;

    let mut bytes = Vec::new();

    io::stdin()
        .lock()
        .take(MOST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| Error::Read {
            path: asked(),
            source,
        })?;

    if bytes.len() as u64 > MOST_BYTES {
        return Err(Error::TooBig {
            path: asked(),
            most: MOST_BYTES,
        });
    }

    let small = cut.made_of(&bytes, side)?;

    io::stdout()
        .write_all(&small.bytes)
        .map_err(|source| Error::NotEncoded { source })
}

fn is_held_back() -> io::Result<()> {
    const MEMORY: u64 = 2 << 30;
    const SECONDS: u64 = 5;

    for (resource, most) in [
        (Resource::As, MEMORY),
        (Resource::Cpu, SECONDS),
        (Resource::Core, 0),
        (Resource::Fsize, 0),
        (Resource::Nproc, 0),
    ] {
        setrlimit(
            resource,
            Rlimit {
                current: Some(most),
                maximum: Some(most),
            },
        )?;
    }

    Ok(())
}

pub fn made_small_outside(path: &Path, side: u32, cut: Cut) -> Result<Pixels> {
    made_small_by(Path::new(THIS_PROGRAM), path, side, cut)
}

fn made_small_by(program: &Path, path: &Path, side: u32, cut: Cut) -> Result<Pixels> {
    const PATIENCE: Duration = Duration::from_secs(8);

    let (file, _) = opened(path)?;
    let failed = |source| Error::NoHelper { source };
    let mut helper = Command::new(program)
        .args([ASKED, &side.to_string(), cut.name()])
        .env_clear()
        .current_dir("/")
        .stdin(file)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map(Helper)
        .map_err(failed)?;
    let size = square(side);
    let whole = size.width as usize * size.height as usize * Pixels::BYTES_OF_ONE;
    let mut bytes = Vec::with_capacity(whole);

    if let Some(said) = helper.0.stdout.take() {
        heard(said, &mut bytes, whole, Instant::now() + PATIENCE).map_err(failed)?;
    }

    if bytes.len() != whole {
        return Err(Error::NotMadeSmall {
            path: path.to_path_buf(),
        });
    }

    Ok(Pixels { size, bytes })
}

fn heard(
    mut said: ChildStdout,
    bytes: &mut Vec<u8>,
    whole: usize,
    until: Instant,
) -> io::Result<()> {
    const AT_ONCE: usize = 64 * 1024;

    let mut room = vec![0; AT_ONCE];

    while bytes.len() <= whole {
        let left = until.saturating_duration_since(Instant::now());
        let patience = Timespec::try_from(left).unwrap_or_default();
        let is_ready = match poll(
            &mut [PollFd::new(&said.as_fd(), PollFlags::IN)],
            Some(&patience),
        ) {
            Ok(ready) => ready > 0,
            Err(Errno::INTR) => continue,
            Err(errno) => return Err(errno.into()),
        };

        if !is_ready {
            return Err(io::ErrorKind::TimedOut.into());
        }

        match said.read(&mut room)? {
            0 => return Ok(()),
            length => bytes.extend_from_slice(&room[..length]),
        }
    }

    Ok(())
}

fn square(side: u32) -> Size {
    let across = i32::try_from(side.min(LARGEST_SIDE)).unwrap_or_default();

    Size {
        width: across,
        height: across,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        process,
    };

    use vde_core::{Pixels, Size};

    use super::{Cut, made_small_by};
    use crate::{error::Error, write_a_png};

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("vde-picture-outside-{name}-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn helper(folder: &Path, does: &str) -> PathBuf {
        let program = folder.join("helper");

        fs::write(&program, format!("#!/bin/sh\n{does}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        program
    }

    #[test]
    fn a_picture_is_cut_to_a_square_or_a_circle() {
        let red = Pixels {
            size: Size {
                width: 40,
                height: 20,
            },
            bytes: [0, 0, 255, 255].repeat(40 * 20),
        };
        let mut written = Vec::new();

        write_a_png(&red, &mut written).unwrap();

        let square = Cut::Square.made_of(&written, 8).unwrap();
        let round = Cut::Round.made_of(&written, 8).unwrap();

        assert_eq!(square.bytes, [0, 0, 255, 255].repeat(8 * 8));
        assert_eq!(round.bytes[..4], [0, 0, 0, 0]);
        assert_eq!(round.bytes[4 * (8 * 4 + 4)..][..4], [0, 0, 255, 255]);
    }

    #[test]
    fn only_as_much_as_a_picture_is_taken_from_the_helper() {
        let folder = folder("much");
        let picture = folder.join("picture");

        fs::write(&picture, "anything").unwrap();

        let made = |does: &str| made_small_by(&helper(&folder, does), &picture, 4, Cut::Square);
        let made_right = made("head -c 64 /dev/zero").unwrap();

        assert_eq!(made_right.bytes, [0; 64]);

        for wrong in ["head -c 63 /dev/zero", "cat /dev/zero", "exit 1"] {
            assert!(
                matches!(made(wrong), Err(Error::NotMadeSmall { .. })),
                "{wrong}"
            );
        }

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_helper_is_given_the_open_file_and_no_surroundings() {
        let folder = folder("given");
        let picture = folder.join("picture");

        fs::write(&picture, "0123456789abcdef").unwrap();

        let does = r#"[ -z "$HOME" ] && [ "$1 $2 $3" = "--make-a-picture-small 2 round" ] && cat"#;
        let made = made_small_by(&helper(&folder, does), &picture, 2, Cut::Round).unwrap();

        assert_eq!(made.bytes, b"0123456789abcdef");

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn nothing_but_a_file_is_handed_over() {
        let folder = folder("kind");

        assert!(matches!(
            made_small_by(&helper(&folder, "cat"), &folder, 2, Cut::Round),
            Err(Error::NotAFile { .. })
        ));

        fs::remove_dir_all(folder).unwrap();
    }
}
