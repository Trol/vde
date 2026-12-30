use std::{io, os::fd::OwnedFd, thread};

use jiff::ZonedDateTime;
use rustix::{
    io::Errno,
    time::{
        Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create,
        timerfd_settime,
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    pub day: String,
    pub time: String,
    pub date: String,
}

pub struct Clock {
    timer: OwnedFd,
}

impl Moment {
    pub fn at(now: &ZonedDateTime) -> Self {
        Self {
            day: now.strftime("%a %-d %b").to_string(),
            time: now.strftime("%H:%M").to_string(),
            date: now.strftime("%A, %-d %B %Y").to_string(),
        }
    }

    pub fn now() -> Self {
        Self::at(&ZonedDateTime::now())
    }
}

impl Clock {
    pub fn new() -> io::Result<Self> {
        let timer = timerfd_create(TimerfdClockId::Realtime, TimerfdFlags::CLOEXEC)?;

        Ok(Self { timer })
    }

    pub fn tell_every_minute(self, told: impl Fn(Moment) -> bool + Send + 'static) {
        thread::spawn(move || self.goes_on(told));
    }

    fn goes_on(&self, told: impl Fn(Moment) -> bool) -> io::Result<()> {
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

            if !told(Moment::at(&now)) {
                return Ok(());
            }

            match rustix::io::read(&self.timer, &mut [0; size_of::<u64>()]) {
                Ok(_) | Err(Errno::CANCELED | Errno::INTR) => {}
                Err(errno) => return Err(errno.into()),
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

    use jiff::{civil::date, tz};

    use super::{Clock, Moment, next_minute};

    #[test]
    fn a_day_and_a_time_are_told_in_the_zone_they_are_of() {
        let now = date(2026, 3, 5)
            .at(7, 4, 59, 0)
            .to_zoned_datetime(tz::TimeZone::fixed(tz::offset(1)))
            .unwrap();

        assert_eq!(
            Moment::at(&now),
            Moment {
                day: "Thu 5 Mar".to_owned(),
                time: "07:04".to_owned(),
                date: "Thursday, 5 March 2026".to_owned(),
            }
        );
    }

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
