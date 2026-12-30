use std::time::Duration;

use vde_pace::{Clock, Frame, Refresh};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Stale,
    Planned(Frame),
    Awaited { shown: Duration },
    Fresh,
}

pub struct Rhythm {
    refresh: Refresh,
    clock: Clock,
    step: Step,
    began: Option<Duration>,
    has_changed: bool,
}

impl Rhythm {
    pub const fn new(refresh: Refresh) -> Self {
        Self {
            refresh,
            clock: Clock::new(refresh),
            step: Step::Stale,
            began: None,
            has_changed: false,
        }
    }

    pub fn is_at_rest(&self) -> bool {
        self.step == Step::Fresh
    }

    pub fn has_changed(&mut self) {
        match self.step {
            Step::Fresh => self.step = Step::Stale,
            Step::Awaited { .. } => self.has_changed = true,
            Step::Stale | Step::Planned(_) => {}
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

    pub fn next_beat(&self, now: Duration) -> Duration {
        match self.step {
            Step::Planned(frame) => frame.shown,
            Step::Awaited { shown } => self.clock.next(now.max(shown)).shown,
            Step::Stale | Step::Fresh => self.clock.next(now).shown,
        }
    }

    pub fn begins(&mut self, now: Duration) {
        self.began = Some(now);
        self.step = Step::Awaited {
            shown: self.next_beat(now),
        };
    }

    pub const fn had_nothing_to_show(&mut self) {
        self.step = Step::Fresh;
    }

    pub fn was_drawn(&mut self, now: Duration) {
        if let Some(began) = self.began.take() {
            self.clock.was_drawn_in(now.saturating_sub(began));
        }
    }

    pub fn was_shown(&mut self, at: Duration) -> bool {
        let was_awaited = matches!(self.step, Step::Awaited { .. });

        if was_awaited {
            self.clock.was_shown(at);
            self.step = if std::mem::take(&mut self.has_changed) {
                Step::Stale
            } else {
                Step::Fresh
            };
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
    fn a_change_is_drawn_once_and_after_the_frame_it_came_too_late_for() {
        let mut rhythm = rhythm();

        rhythm.starts(ms(100));
        rhythm.has_changed();
        rhythm.begins(ms(100));
        rhythm.has_changed();
        rhythm.has_changed();

        assert_eq!(rhythm.starts(ms(101)), None);

        rhythm.was_shown(ms(110));
        assert!(rhythm.starts(ms(111)).is_some());

        rhythm.begins(ms(112));
        rhythm.was_shown(ms(120));
        assert_eq!(rhythm.starts(ms(121)), None);

        rhythm.has_changed();
        assert!(rhythm.starts(ms(122)).is_some());
    }

    #[test]
    fn a_frame_with_nothing_new_is_left_out_and_the_next_change_is_drawn() {
        let mut rhythm = rhythm();

        rhythm.starts(ms(100));
        rhythm.had_nothing_to_show();
        assert_eq!(rhythm.starts(ms(200)), None);

        rhythm.has_changed();
        assert_eq!(rhythm.starts(ms(300)), Some(ms(300)));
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
