mod compositor;
mod patches;
mod waiting;

use std::{
    io::{BufRead, BufReader},
    os::fd::BorrowedFd,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use vde_stream::stand_ins::{Consumer, Daemon};

use crate::compositor::{Compositor, SCREEN, WINDOW};

const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug)]
pub enum What {
    Screen,
    Window,
}

pub struct Film {
    child: Child,
    _stdin: ChildStdin,
    pub node: u32,
}

impl Film {
    pub fn of(daemon: &Daemon, compositor: &Compositor, what: What) -> Self {
        let (kind, name) = match what {
            What::Screen => ("screen", SCREEN),
            What::Window => ("window", WINDOW),
        };

        let mut child = Command::new(env!("CARGO_BIN_EXE_vde-cast"))
            .args([kind, name])
            .env("WAYLAND_DISPLAY", compositor.socket())
            .env("PIPEWIRE_RUNTIME_DIR", daemon.folder())
            .env("XDG_RUNTIME_DIR", daemon.folder())
            .env_remove("WAYLAND_SOCKET")
            .env_remove("PIPEWIRE_REMOTE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();

        let stdin = child.stdin.take().unwrap();
        let mut told = BufReader::new(child.stdout.take().unwrap());
        let (says, said) = mpsc::channel();

        thread::spawn(move || {
            let mut line = String::new();

            told.read_line(&mut line).map(|_| says.send(line))
        });

        let mut film = Self {
            child,
            _stdin: stdin,
            node: 0,
        };
        let line = said.recv_timeout(PATIENCE).expect("vde-cast said nothing");
        let node = line.split(' ').next().and_then(|node| node.parse().ok());

        film.node = node.unwrap_or_else(|| panic!("vde-cast named no node: {line:?}"));
        film
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn until(viewer: &mut Consumer, what: &str, mut is_so: impl FnMut(&mut Consumer) -> bool) {
    let asked = Instant::now();

    while !is_so(viewer) {
        assert!(asked.elapsed() < PATIENCE, "waited too long for {what}");

        waits(viewer);
        viewer.look();
    }
}

pub fn waits(viewer: &Consumer) {
    let fds: Vec<BorrowedFd<'_>> = viewer.waits_on().collect();
    let mut polled: Vec<PollFd<'_>> = fds
        .iter()
        .map(|fd| PollFd::from_borrowed_fd(*fd, PollFlags::IN))
        .collect();
    let soon = Timespec {
        tv_sec: 0,
        tv_nsec: 2_000_000,
    };

    poll(&mut polled, Some(&soon)).unwrap();
}

pub fn joins(viewer: &mut Consumer, node: u32) {
    until(viewer, "both ends to be there", |viewer| {
        viewer.finds_both_ends(node)
    });
    viewer.watches(node);
    viewer.is_linked_to(node);
}
