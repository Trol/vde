use std::{
    fmt, io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    sync::Arc,
};

use drm::{
    Device as _, DriverCapability,
    control::{Device as ControlDevice, syncobj::Handle},
};
use rustix::event::{EventfdFlags, eventfd};

use crate::{
    card::Card,
    error::{Error, Result},
};

struct Keeper(OwnedFd);

impl AsFd for Keeper {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl drm::Device for Keeper {}

impl ControlDevice for Keeper {}

#[derive(Clone)]
pub struct Timelines(Arc<Keeper>);

impl Timelines {
    pub fn of(card: &Card) -> Result<Option<Self>> {
        let fd = card
            .as_fd()
            .try_clone_to_owned()
            .map_err(|source| Error::Timeline { source })?;
        let timelines = Self(Arc::new(Keeper(fd)));
        let has_points = timelines
            .0
            .get_driver_capability(DriverCapability::TimelineSyncObj)
            .is_ok_and(|told| told != 0);

        let tells = has_points
            && timelines
                .started()
                .and_then(|timeline| timeline.when_reached(1))
                .is_ok();

        Ok(tells.then_some(timelines))
    }

    pub fn started(&self) -> Result<Timeline> {
        self.kept(self.0.create_syncobj(false))
    }

    pub fn given(&self, fd: BorrowedFd<'_>) -> Result<Timeline> {
        self.kept(self.0.fd_to_syncobj(fd, false))
    }

    fn kept(&self, handle: io::Result<Handle>) -> Result<Timeline> {
        Ok(Timeline {
            handle: handle.map_err(|source| Error::Timeline { source })?,
            keeper: Arc::clone(&self.0),
        })
    }
}

pub struct Timeline {
    handle: Handle,
    keeper: Arc<Keeper>,
}

impl fmt::Debug for Timeline {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.handle.fmt(formatter)
    }
}

impl Timeline {
    pub fn when_reached(&self, point: u64) -> Result<OwnedFd> {
        let reached =
            eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).map_err(|errno| {
                Error::Timeline {
                    source: errno.into(),
                }
            })?;

        self.keeper
            .syncobj_eventfd(self.handle, point, reached.as_fd(), false)
            .map_err(|source| Error::Timeline { source })?;
        Ok(reached)
    }

    pub fn reach(&self, point: u64) -> Result<()> {
        self.keeper
            .syncobj_timeline_signal(&[self.handle], &[point])
            .map_err(|source| Error::Timeline { source })
    }

    pub fn shared(&self) -> Result<OwnedFd> {
        self.keeper
            .syncobj_to_fd(self.handle, false)
            .map_err(|source| Error::Timeline { source })
    }
}

impl Drop for Timeline {
    fn drop(&mut self) {
        let _ = self.keeper.destroy_syncobj(self.handle);
    }
}

#[cfg(test)]
mod tests {
    use std::os::fd::{AsFd, OwnedFd};

    use rustix::event::{PollFd, PollFlags, Timespec, poll};

    use super::Timelines;
    use crate::card::{Card, cards};

    fn is_reached(fd: &OwnedFd) -> bool {
        poll(
            &mut [PollFd::new(fd, PollFlags::IN)],
            Some(&Timespec::default()),
        )
        .unwrap()
            == 1
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn a_point_is_told_when_it_is_reached_by_another_who_shares_the_timeline() {
        let timelines = cards()
            .unwrap()
            .iter()
            .find_map(|path| Timelines::of(&Card::open(path).unwrap()).unwrap())
            .unwrap();
        let ours = timelines.started().unwrap();

        let theirs = timelines.given(ours.shared().unwrap().as_fd()).unwrap();
        let second = ours.when_reached(2).unwrap();

        theirs.reach(1).unwrap();

        assert!(!is_reached(&second));

        theirs.reach(2).unwrap();

        assert!(is_reached(&second));
        assert!(is_reached(&ours.when_reached(1).unwrap()));
    }
}
