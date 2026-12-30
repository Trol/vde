use std::{
    os::fd::OwnedFd,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::{Errno, Result},
    net::{
        AddressFamily, RecvFlags, SocketFlags, SocketType, bind,
        netlink::{KOBJECT_UEVENT, SocketAddrNetlink},
        recv, socket_with,
    },
};

#[derive(Debug)]
pub struct Uevents {
    socket: OwnedFd,
}

impl Uevents {
    pub fn heard() -> Result<Self> {
        const OF_THE_KERNEL: u32 = 1;

        let socket = socket_with(
            AddressFamily::NETLINK,
            SocketType::DGRAM,
            SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
            Some(KOBJECT_UEVENT),
        )?;

        bind(&socket, &SocketAddrNetlink::new(0, OF_THE_KERNEL))?;
        Ok(Self { socket })
    }

    pub fn wait_for(&self, subsystem: &str, at_most: Option<Duration>) -> Result<()> {
        const LONGEST: usize = 8192;

        let until = at_most.map(|at_most| Instant::now() + at_most);
        let mut told = [0; LONGEST];

        loop {
            let left = until.map(|until| until.saturating_duration_since(Instant::now()));

            if left.is_some_and(|left| left.is_zero()) {
                return Ok(());
            }

            let left = left.and_then(|left| Timespec::try_from(left).ok());

            match poll(
                &mut [PollFd::new(&self.socket, PollFlags::IN)],
                left.as_ref(),
            ) {
                Ok(_) | Err(Errno::INTR) => {}
                Err(errno) => return Err(errno),
            }

            let mut is_heard = false;

            loop {
                match recv(&self.socket, &mut told[..], RecvFlags::empty()) {
                    Ok((read, _)) => is_heard |= is_about(&told[..read], subsystem),
                    Err(Errno::AGAIN) => break,
                    Err(Errno::INTR) => {}
                    Err(Errno::NOBUFS) => is_heard = true,
                    Err(errno) => return Err(errno),
                }
            }

            if is_heard {
                return Ok(());
            }
        }
    }
}

fn is_about(told: &[u8], subsystem: &str) -> bool {
    told.split(|byte| *byte == 0)
        .filter_map(|line| line.strip_prefix(b"SUBSYSTEM="))
        .any(|named| named == subsystem.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Uevents, is_about};

    #[test]
    fn what_the_kernel_says_is_told_apart_by_what_it_is_about() {
        let told = b"change@/devices/BAT0\0ACTION=change\0SUBSYSTEM=power_supply\0SEQNUM=7\0";

        assert!(is_about(told, "power_supply"));
        assert!(!is_about(told, "power"));
        assert!(!is_about(told, "drm"));
    }

    #[test]
    fn nobody_waits_longer_than_they_would() {
        let uevents = Uevents::heard().unwrap();

        uevents
            .wait_for("nothing.of.this.name", Some(Duration::from_millis(20)))
            .unwrap();
    }
}
