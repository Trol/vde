use std::{io, os::fd::OwnedFd, thread};

use jiff::ZonedDateTime;
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
    time::{
        Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create,
        timerfd_settime,
    },
};
use vde_dates::ZoneWatch;

pub struct Clock {
    timer: OwnedFd,
}

impl Clock {
    pub fn new() -> io::Result<Self> {
        let timer = timerfd_create(TimerfdClockId::Realtime, TimerfdFlags::CLOEXEC)?;

        Ok(Self { timer })
    }

    pub fn tell_every_minute(self, told: impl Fn(ZonedDateTime) -> bool + Send + 'static) {
        thread::spawn(move || self.goes_on(told));
    }

    fn goes_on(&self, told: impl Fn(ZonedDateTime) -> bool) -> io::Result<()> {
        let mut zone = ZoneWatch::new().ok();

        loop {
            let now = ZonedDateTime::now();

            timerfd_settime(
                &self.timer,
                TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET,
                &Itimerspec {
                    it_interval: Timespec::default(),
                    it_value: Timespec {
                        tv_sec: next_minute(now.timestamp().as_second()),
                        tv_nsec: 0,
                    },
                },
            )?;

            if !told(now) {
                return Ok(());
            }

            self.wait_for_another_minute(&mut zone)?;
        }
    }

    fn wait_for_another_minute(&self, zone: &mut Option<ZoneWatch>) -> io::Result<()> {
        loop {
            let timer = PollFd::new(&self.timer, PollFlags::IN);
            let mut polled = vec![timer];

            polled.extend(zone.as_ref().map(|zone| PollFd::new(zone, PollFlags::IN)));

            match poll(&mut polled, None) {
                Ok(_) => {}
                Err(Errno::INTR) => continue,
                Err(errno) => return Err(errno.into()),
            }

            if !polled[0].revents().is_empty() {
                return match rustix::io::read(&self.timer, &mut [0; size_of::<u64>()]) {
                    Ok(_) | Err(Errno::CANCELED | Errno::INTR) => Ok(()),
                    Err(errno) => Err(errno.into()),
                };
            }

            match zone.as_mut().map(ZoneWatch::is_another_now) {
                Some(Ok(true)) => return Ok(()),
                Some(Err(_)) => *zone = None,
                Some(Ok(false)) | None => {}
            }
        }
    }
}

const fn next_minute(second: i64) -> i64 {
    const MINUTE: i64 = 60;

    (second.div_euclid(MINUTE) + 1) * MINUTE
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, time::Duration};

    use super::{Clock, next_minute};

    #[test]
    fn a_clock_is_wound_for_the_minute_after_this_one() {
        assert_eq!(next_minute(0), 60);
        assert_eq!(next_minute(59), 60);
        assert_eq!(next_minute(60), 120);
    }

    #[test]
    fn the_time_is_told_at_once() {
        let (sender, told) = channel();

        Clock::new()
            .unwrap()
            .tell_every_minute(move |now| sender.send(now).is_ok());

        assert!(told.recv_timeout(Duration::from_secs(5)).is_ok());
    }
}
