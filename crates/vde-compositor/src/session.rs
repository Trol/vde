use std::{fs, os::unix::net::UnixStream};

use rustix::{
    net::sockopt::socket_peercred,
    process::{Pid, getppid},
};

#[derive(Clone, Copy, Debug)]
pub struct Session(Option<Pid>);

impl Session {
    pub fn of_this_process() -> Self {
        Self(getppid().filter(|parent| !parent.is_init()))
    }

    pub fn started(self, client: &UnixStream) -> bool {
        self.0.is_some()
            && self.0 == getppid()
            && socket_peercred(client).is_ok_and(|peer| parent_of(peer.pid) == self.0)
    }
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
mod tests {
    use std::os::unix::net::UnixStream;

    use rustix::process::getpid;

    use super::{Session, parent_in};

    #[test]
    fn a_process_is_not_taken_for_another_by_its_name() {
        assert_eq!(parent_in("7 (vde-panel) S 5 7 7 0"), Some(5));
        assert_eq!(parent_in("7 (evil) S 1 ) S 9 7 7 0"), Some(9));
        assert_eq!(parent_in("7 (cut"), None);
    }

    #[test]
    fn who_was_started_beside_is_known_and_nobody_is_without_a_session() {
        let (one, _other) = UnixStream::pair().unwrap();

        assert!(Session::of_this_process().started(&one));
        assert!(!Session(None).started(&one));
        assert!(!Session(Some(getpid())).started(&one));
    }
}
