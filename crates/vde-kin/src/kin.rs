use std::{
    fs, io,
    os::{
        fd::OwnedFd,
        unix::{fs::MetadataExt, net::UnixStream},
    },
    path::{Path, PathBuf},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::sockopt::socket_peercred,
    process::{Pid, PidfdFlags, getppid, pidfd_open},
};

const FURTHEST: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kin {
    Part,
    Helper,
    Stranger,
}

#[derive(Debug)]
struct Held {
    pid: Pid,
    pidfd: OwnedFd,
}

#[derive(Debug)]
struct Home {
    folder: PathBuf,
    mounts: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    AtHome,
    Elsewhere,
    Hidden,
}

#[derive(Debug)]
pub struct Session {
    leader: Option<Held>,
    home: Option<Home>,
    helpers: Vec<Held>,
}

impl Held {
    fn of(pid: Pid) -> Option<Self> {
        let pidfd = pidfd_open(pid, PidfdFlags::empty()).ok()?;

        Some(Self { pid, pidfd })
    }

    fn is_alive(&self) -> bool {
        let mut polled = [PollFd::new(&self.pidfd, PollFlags::IN)];

        poll(&mut polled, Some(&Timespec::default())).is_ok() && polled[0].revents().is_empty()
    }
}

impl Home {
    fn at(folder: PathBuf) -> Option<Self> {
        let mounts = fs::metadata("/proc/self/ns/mnt").ok()?.ino();

        Some(Self { folder, mounts })
    }

    fn sees(&self, process: Pid) -> Seen {
        let told = format!("/proc/{}", process.as_raw_nonzero());
        let program = fs::read_link(format!("{told}/exe"));
        let mounts = fs::metadata(format!("{told}/ns/mnt"));

        match (program, mounts) {
            (Ok(program), Ok(mounts))
                if mounts.ino() == self.mounts && program.parent() == Some(&self.folder) =>
            {
                Seen::AtHome
            }

            (Err(error), _) | (_, Err(error))
                if error.kind() == io::ErrorKind::PermissionDenied =>
            {
                Seen::Hidden
            }

            _ => Seen::Elsewhere,
        }
    }
}

impl Session {
    pub fn of_this_process() -> Self {
        let leader = getppid().filter(|parent| !parent.is_init());
        let folder = fs::read_link("/proc/self/exe")
            .ok()
            .and_then(|program| program.parent().map(Path::to_path_buf));

        Self::led_by(leader, folder)
    }

    pub fn led_by(leader: Option<Pid>, folder: Option<PathBuf>) -> Self {
        Self {
            leader: leader.and_then(Held::of),
            home: folder.and_then(Home::at),
            helpers: Vec::new(),
        }
    }

    pub fn knows(&mut self, client: &UnixStream) -> Kin {
        socket_peercred(client).map_or(Kin::Stranger, |peer| self.knows_the_process(peer.pid))
    }

    pub fn knows_the_process(&mut self, process: Pid) -> Kin {
        self.helpers.retain(Held::is_alive);
        self.looks_up_from(process).unwrap_or(Kin::Stranger)
    }

    pub fn is_from_home(&self, process: Pid) -> bool {
        self.home
            .as_ref()
            .is_some_and(|home| home.sees(process) == Seen::AtHome)
    }

    fn looks_up_from(&mut self, process: Pid) -> Option<Kin> {
        let leader = self.leader.as_ref().filter(|leader| leader.is_alive())?.pid;
        let mut chain = up_to(leader, process)?;

        let top = chain.pop()?;

        if chain.is_empty() {
            return still_stands(leader, &[top]).then_some(Kin::Part);
        }

        let is_top_ours = self
            .home
            .as_ref()
            .is_some_and(|home| home.sees(top.pid) != Seen::Elsewhere);
        let are_all_ours = chain.iter().all(|held| self.is_ours(held.pid));

        chain.push(top);

        if !is_top_ours || !are_all_ours || !still_stands(leader, &chain) {
            return None;
        }

        chain.pop();
        self.remembers(chain);
        Some(Kin::Helper)
    }

    fn is_ours(&self, process: Pid) -> bool {
        match self.home.as_ref().map(|home| home.sees(process)) {
            Some(Seen::AtHome) => true,
            Some(Seen::Hidden) => self.helpers.iter().any(|known| known.pid == process),
            Some(Seen::Elsewhere) | None => false,
        }
    }

    fn remembers(&mut self, helpers: Vec<Held>) {
        for helper in helpers {
            if !self.helpers.iter().any(|known| known.pid == helper.pid) {
                self.helpers.push(helper);
            }
        }
    }
}

fn up_to(leader: Pid, process: Pid) -> Option<Vec<Held>> {
    let mut chain = vec![Held::of(process)?];

    loop {
        let parent = parent_of(chain.last()?.pid)?;

        if parent == leader {
            return Some(chain);
        }

        if chain.len() == FURTHEST || parent.is_init() {
            return None;
        }

        chain.push(Held::of(parent)?);
    }
}

fn still_stands(leader: Pid, chain: &[Held]) -> bool {
    let parents = chain.iter().skip(1).map(|held| held.pid).chain([leader]);

    chain
        .iter()
        .zip(parents)
        .all(|(held, parent)| parent_of(held.pid) == Some(parent) && held.is_alive())
}

fn parent_of(process: Pid) -> Option<Pid> {
    let told = fs::read_to_string(format!("/proc/{}/stat", process.as_raw_nonzero())).ok()?;

    Pid::from_raw(parent_in(&told)?)
}

fn parent_in(told: &str) -> Option<i32> {
    let (_, after_the_name) = told.rsplit_once(')')?;

    after_the_name.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(test)]
mod tests;
