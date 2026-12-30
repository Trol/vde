use std::time::Duration;

use vde_pace::{Clock, Frame, Refresh};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Stale,
    Planned(Frame),
    Awaited,
    Fresh,
}

pub struct Rhythm {
    refresh: Refresh,
    clock: Clock,
    step: Step,
    began: Option<Duration>,
}

impl Rhythm {
    pub const fn new(refresh: Refresh) -> Self {
        Self {
            refresh,
            clock: Clock::new(refresh),
            step: Step::Stale,
            began: None,
        }
    }

    pub fn starts(&mut self, now: Duration) -> Option<Duration> {
        if self.step == Step::Stale {
            self.step = Step::Planned(self.clock.next(now));
        }

        match self.step {
            Step::Planned(frame) => Some(frame.starts),
            _ => None,
        }
    }

    pub const fn begins(&mut self, now: Duration) {
        self.began = Some(now);
        self.step = Step::Awaited;
    }

    pub fn was_drawn(&mut self, now: Duration) {
        if let Some(began) = self.began.take() {
            self.clock.was_drawn_in(now.saturating_sub(began));
        }
    }

    pub fn was_shown(&mut self, at: Duration) -> bool {
        let was_awaited = self.step == Step::Awaited;

        if was_awaited {
            self.clock.was_shown(at);
            self.step = Step::Fresh;
        }

        was_awaited
    }

    pub fn was_taken_away(&mut self) {
        *self = Self::new(self.refresh);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vde_pace::Refresh;

    use super::Rhythm;

    const fn ms(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    fn rhythm() -> Rhythm {
        Rhythm::new(Refresh::Fixed { period: ms(10) })
    }

    #[test]
    fn the_first_frame_is_drawn_at_once_and_nothing_after_it() {
        let mut rhythm = rhythm();

        assert_eq!(rhythm.starts(ms(100)), Some(ms(100)));

        rhythm.begins(ms(100));
        assert_eq!(rhythm.starts(ms(101)), None);

        rhythm.was_drawn(ms(102));
        assert!(rhythm.was_shown(ms(110)));
        assert_eq!(rhythm.starts(ms(500)), None);
    }

    #[test]
    fn a_planned_start_stays_where_it_was_however_often_it_is_asked_for() {
        let mut rhythm = rhythm();

        let planned = rhythm.starts(ms(100));

        assert_eq!(rhythm.starts(ms(104)), planned);
    }

    #[test]
    fn a_screen_taken_away_is_drawn_anew_and_what_it_still_says_is_not_heard() {
        let mut rhythm = rhythm();

        rhythm.starts(ms(100));
        rhythm.begins(ms(100));
        rhythm.was_taken_away();

        assert!(!rhythm.was_shown(ms(110)));
        assert_eq!(rhythm.starts(ms(200)), Some(ms(200)));
    }
}
