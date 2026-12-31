use std::{
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    time::Duration,
};

use jiff::{Timestamp, ZonedDateTime};
use rustix::{
    io::Errno,
    time::{
        Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create,
        timerfd_settime,
    },
};
use vde_config::NightLight;
use vde_dates::{Place, is_warm_at};

const BY_HAND: Duration = Duration::from_millis(500);
const BY_ITSELF: Duration = Duration::from_secs(8);

pub struct Dusk {
    wished: NightLight,
    scheduled: f64,
    from: f64,
    to: f64,
    kelvin: f64,
    began: Duration,
    lasts: Duration,
    steps_at: Option<Duration>,
    previews_until: Option<Duration>,
}

pub struct Alarm(OwnedFd);

impl Dusk {
    pub fn over(wished: NightLight, place: Option<&Place>, at: &ZonedDateTime) -> Self {
        let kelvin = scheduled_at(&wished, place, at);

        Self {
            wished,
            scheduled: kelvin,
            from: kelvin,
            to: kelvin,
            kelvin,
            began: Duration::ZERO,
            lasts: Duration::ZERO,
            steps_at: None,
            previews_until: None,
        }
    }

    pub fn heed(
        &mut self,
        wished: NightLight,
        place: Option<&Place>,
        at: &ZonedDateTime,
        now: Duration,
    ) {
        const PREVIEW: Duration = Duration::from_secs(3);

        if self.wished == wished {
            return;
        }

        let before = std::mem::replace(&mut self.wished, wished);
        let is_only_warmer_or_cooler = before
            == NightLight {
                warmth: before.warmth,
                ..wished
            };

        self.scheduled = scheduled_at(&wished, place, at);
        self.previews_until = None;

        if is_only_warmer_or_cooler && wished.is_on {
            self.previews_until = (!is_warm_at(&wished, place, at)).then_some(now + PREVIEW);
            self.turns_to(f64::from(wished.kelvin()), Duration::ZERO, now);
        } else {
            self.turns_to(self.scheduled, BY_HAND, now);
        }
    }

    pub fn strikes(&mut self, place: Option<&Place>, at: &ZonedDateTime, now: Duration) {
        self.scheduled = scheduled_at(&self.wished, place, at);

        if self.previews_until.is_none() {
            self.turns_to(self.scheduled, BY_ITSELF, now);
        }
    }

    pub fn step(&mut self, now: Duration) {
        const BETWEEN_STEPS: Duration = Duration::from_millis(33);
        const MILLION: f64 = 1_000_000.0;

        if self.previews_until.is_some_and(|until| until <= now) {
            self.previews_until = None;
            self.turns_to(self.scheduled, BY_HAND, now);
        }

        if self.steps_at.is_none_or(|steps| steps > now) {
            return;
        }

        let gone = now.saturating_sub(self.began);

        if gone >= self.lasts {
            self.kelvin = self.to;
            self.steps_at = None;
            return;
        }

        let share = gone.as_secs_f64() / self.lasts.as_secs_f64();
        let [from, to] = [self.from, self.to].map(|kelvin| MILLION / kelvin);

        self.kelvin = MILLION / (from + (to - from) * share);
        self.steps_at = Some(now + BETWEEN_STEPS);
    }

    pub fn due(&self) -> Option<Duration> {
        self.steps_at.into_iter().chain(self.previews_until).min()
    }

    pub fn warmth(&self) -> Option<f64> {
        (self.kelvin < f64::from(NightLight::COOLEST)).then_some(self.kelvin)
    }

    fn turns_to(&mut self, to: f64, lasts: Duration, now: Duration) {
        if self.to == to && !lasts.is_zero() {
            return;
        }

        self.from = self.kelvin;
        self.to = to;
        self.began = now;
        self.lasts = lasts;
        self.steps_at = (self.kelvin != to).then_some(now);
    }
}

impl Alarm {
    pub fn new() -> io::Result<Self> {
        let timer = timerfd_create(
            TimerfdClockId::Realtime,
            TimerfdFlags::NONBLOCK | TimerfdFlags::CLOEXEC,
        )?;

        Ok(Self(timer))
    }

    pub fn set(&self, at: Option<Timestamp>) -> io::Result<()> {
        const NEVER: Timespec = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };

        let rings = Itimerspec {
            it_interval: NEVER,
            it_value: at.map_or(NEVER, |at| Timespec {
                tv_sec: at.as_second(),
                tv_nsec: 0,
            }),
        };

        timerfd_settime(
            &self.0,
            TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET,
            &rings,
        )?;
        Ok(())
    }

    pub fn has_rung(&self) -> io::Result<()> {
        match rustix::io::read(&self.0, &mut [0; 8]) {
            Ok(_) | Err(Errno::CANCELED | Errno::AGAIN) => Ok(()),
            Err(errno) => Err(errno.into()),
        }
    }
}

impl AsFd for Alarm {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

fn scheduled_at(wished: &NightLight, place: Option<&Place>, at: &ZonedDateTime) -> f64 {
    f64::from(if is_warm_at(wished, place, at) {
        wished.kelvin()
    } else {
        NightLight::COOLEST
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};
    use vde_config::NightLight;

    use super::{BY_HAND, BY_ITSELF, Dusk};

    const ON: NightLight = NightLight {
        is_on: true,
        when: vde_config::When::Hours,
        from: vde_config::OfDay::at(20, 0),
        to: vde_config::OfDay::at(7, 0),
        warmth: 3400,
    };

    fn at(hour: u32) -> ZonedDateTime {
        format!("2026-12-21T{hour:02}:00:00Z")
            .parse::<Timestamp>()
            .unwrap()
            .to_zoned_datetime(TimeZone::UTC)
    }

    fn seconds(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    fn run(dusk: &mut Dusk, from: Duration) -> Vec<(Duration, Option<f64>)> {
        let mut now = from;
        let mut shown = Vec::new();

        loop {
            dusk.step(now);
            shown.push((now, dusk.warmth()));

            match dusk.due() {
                Some(due) => now = due,
                None => return shown,
            }
        }
    }

    #[test]
    fn a_session_begun_at_night_is_warm_at_once_and_has_nothing_to_wake_for() {
        let night = Dusk::over(ON, None, &at(23));
        let day = Dusk::over(ON, None, &at(12));

        assert_eq!(night.warmth(), Some(3400.0));
        assert_eq!(day.warmth(), None);
        assert_eq!(night.due(), None);
        assert_eq!(day.due(), None);
    }

    #[test]
    fn the_evening_comes_over_some_seconds_and_then_rests() {
        let mut dusk = Dusk::over(ON, None, &at(19));

        dusk.strikes(None, &at(20), seconds(100.0));

        let shown = run(&mut dusk, seconds(100.0));
        let (ended, last) = *shown.last().unwrap();

        assert!(shown.len() > 100);
        assert_eq!(shown[0].1, None);
        assert!(ended >= seconds(100.0) + BY_ITSELF);
        assert!(ended < seconds(100.1) + BY_ITSELF);
        assert_eq!(last, Some(3400.0));
        assert_eq!(dusk.due(), None);
        assert!(
            shown
                .windows(2)
                .all(|pair| pair[0].1.unwrap_or(6500.0) >= pair[1].1.unwrap())
        );
    }

    #[test]
    fn the_morning_takes_the_warmth_away_again() {
        let mut dusk = Dusk::over(ON, None, &at(6));

        dusk.strikes(None, &at(7), Duration::ZERO);

        assert_eq!(run(&mut dusk, Duration::ZERO).last().unwrap().1, None);
    }

    #[test]
    fn a_switch_turned_by_hand_is_quick() {
        let mut dusk = Dusk::over(NightLight::default(), None, &at(23));

        dusk.heed(ON, None, &at(23), Duration::ZERO);

        let (ended, last) = *run(&mut dusk, Duration::ZERO).last().unwrap();

        assert_eq!(last, Some(3400.0));
        assert!(ended >= BY_HAND && ended < BY_HAND * 2);
    }

    #[test]
    fn a_slider_that_is_dragged_is_followed_at_once() {
        let mut dusk = Dusk::over(ON, None, &at(23));

        dusk.heed(
            NightLight { warmth: 2500, ..ON },
            None,
            &at(23),
            seconds(1.0),
        );
        dusk.step(seconds(1.0));

        assert_eq!(dusk.warmth(), Some(2500.0));
        assert_eq!(dusk.due(), None);
    }

    #[test]
    fn a_warmth_chosen_by_day_is_shown_for_a_moment_and_taken_back() {
        let mut dusk = Dusk::over(ON, None, &at(12));

        dusk.heed(
            NightLight { warmth: 2500, ..ON },
            None,
            &at(12),
            seconds(1.0),
        );
        dusk.step(seconds(1.0));

        assert_eq!(dusk.warmth(), Some(2500.0));
        assert_eq!(dusk.due(), Some(seconds(4.0)));
        assert_eq!(run(&mut dusk, seconds(4.0)).last().unwrap().1, None);
    }

    #[test]
    fn a_setting_that_says_the_same_again_wakes_nothing() {
        let mut dusk = Dusk::over(ON, None, &at(23));

        dusk.heed(ON, None, &at(23), seconds(1.0));
        dusk.strikes(None, &at(23), seconds(2.0));

        assert_eq!(dusk.due(), None);
    }
}
