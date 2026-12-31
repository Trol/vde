use std::time::Duration;

use vde_pace::{Clock, Frame, Refresh};

use crate::shell::Haste;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Stale { can_wait: bool },
    Planned { frame: Frame, can_wait: bool },
    Awaited { shown: Duration, haste: Haste },
    Fresh,
}

pub struct Rhythm {
    refresh: Refresh,
    haste: Haste,
    clock: Clock,
    step: Step,
    began: Option<Duration>,
    missed: Option<Step>,
}

impl Rhythm {
    pub const fn new(refresh: Refresh) -> Self {
        Self {
            refresh,
            haste: Haste::AtTheBeat,
            clock: Clock::new(refresh),
            step: Step::Stale { can_wait: false },
            began: None,
            missed: None,
        }
    }

    pub fn is_at_rest(&self) -> bool {
        self.step == Step::Fresh
    }

    pub fn is_in_haste(&self) -> bool {
        self.haste == Haste::AtOnce
    }

    pub fn turns_to(&mut self, refresh: Refresh) {
        if self.refresh == refresh {
            return;
        }

        self.refresh = refresh;
        self.clock.turns_to(refresh);

        if let Step::Planned { can_wait, .. } = self.step {
            self.step = Step::Stale { can_wait };
        }
    }

    pub fn hurries(&mut self, haste: Haste) {
        if self.haste == haste {
            return;
        }

        self.haste = haste;

        if let Step::Planned { can_wait, .. } = self.step {
            self.step = Step::Stale { can_wait };
        }
    }

    pub const fn has_changed(&mut self) {
        const NOW: Step = Step::Stale { can_wait: false };

        match self.step {
            Step::Fresh | Step::Stale { can_wait: true } | Step::Planned { can_wait: true, .. } => {
                self.step = NOW
            }

            Step::Awaited { .. } => self.missed = Some(NOW),
            Step::Stale { .. } | Step::Planned { .. } => {}
        }
    }

    pub fn has_changed_a_little(&mut self) {
        const AT_LEISURE: Step = Step::Stale { can_wait: true };

        match self.step {
            Step::Fresh => self.step = AT_LEISURE,

            Step::Awaited { .. } => {
                self.missed.get_or_insert(AT_LEISURE);
            }

            Step::Stale { .. } | Step::Planned { .. } => {}
        }
    }

    pub fn starts(&mut self, now: Duration) -> Option<Duration> {
        if let Step::Stale { can_wait } = self.step {
            let frame = match (can_wait, self.haste) {
                (true, _) => self.clock.next_at_leisure(now),
                (false, Haste::AtTheBeat) => self.clock.next(now),

                (false, Haste::AtOnce) => Frame {
                    starts: now,
                    shown: now,
                },
            };

            self.step = Step::Planned { frame, can_wait };
        }

        match self.step {
            Step::Planned { frame, .. } => Some(frame.starts),
            _ => None,
        }
    }

    pub fn next_beat(&self, now: Duration) -> Duration {
        match self.step {
            Step::Planned {
                frame,
                can_wait: false,
            } => frame.shown,
            Step::Awaited { shown, .. } => self.clock.next(now.max(shown)).shown,
            Step::Stale { .. } | Step::Planned { .. } | Step::Fresh => self.clock.next(now).shown,
        }
    }

    pub const fn shows_at(&self, now: Duration) -> Duration {
        match self.step {
            Step::Awaited { shown, .. } => shown,
            Step::Fresh | Step::Stale { .. } | Step::Planned { .. } => now,
        }
    }

    pub fn begins(&mut self, now: Duration, haste: Haste) {
        self.began = Some(now);
        self.step = Step::Awaited {
            shown: self.next_beat(now),
            haste,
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

    pub fn was_shown(&mut self, at: Duration) -> Option<Haste> {
        let Step::Awaited { haste, .. } = self.step else {
            return None;
        };

        if haste == Haste::AtTheBeat || self.refresh.varies() {
            self.clock.was_shown(at);
        }

        self.step = self.missed.take().unwrap_or(Step::Fresh);
        Some(haste)
    }

    pub fn was_taken_away(&mut self) {
        *self = Self {
            haste: self.haste,
            ..Self::new(self.refresh)
        };
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vde_pace::Refresh;

    use super::Rhythm;
    use crate::shell::Haste;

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

        rhythm.begins(ms(100), Haste::AtTheBeat);

        assert_eq!(rhythm.starts(ms(101)), None);

        rhythm.was_drawn(ms(102));

        assert_eq!(rhythm.was_shown(ms(110)), Some(Haste::AtTheBeat));
        assert_eq!(rhythm.starts(ms(500)), None);
    }

    #[test]
    fn a_change_is_drawn_once_and_after_the_frame_it_came_too_late_for() {
        let mut rhythm = rhythm();

        rhythm.starts(ms(100));
        rhythm.has_changed();
        rhythm.begins(ms(100), Haste::AtTheBeat);
        rhythm.has_changed();
        rhythm.has_changed();

        assert_eq!(rhythm.starts(ms(101)), None);

        rhythm.was_shown(ms(110));

        assert!(rhythm.starts(ms(111)).is_some());

        rhythm.begins(ms(112), Haste::AtTheBeat);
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
    fn a_little_change_waits_for_a_large_one_where_the_refresh_varies() {
        let variable = Refresh::Variable {
            shortest: ms(5),
            longest: ms(40),
        };
        let mut rhythm = rhythm();

        rhythm.starts(ms(100));
        rhythm.begins(ms(100), Haste::AtTheBeat);
        rhythm.turns_to(variable);
        rhythm.has_changed_a_little();

        assert_eq!(rhythm.was_shown(ms(110)), Some(Haste::AtTheBeat));

        let at_leisure = rhythm.starts(ms(111)).unwrap();

        assert!(at_leisure > ms(140), "{at_leisure:?}");

        rhythm.has_changed();

        let now = rhythm.starts(ms(116)).unwrap();

        assert!(now <= ms(117), "{now:?}");
    }

    #[test]
    fn a_picture_in_haste_starts_at_once_and_does_not_move_the_beat() {
        let mut rhythm = rhythm();

        rhythm.starts(ms(100));
        rhythm.begins(ms(100), Haste::AtTheBeat);
        rhythm.was_shown(ms(110));
        rhythm.has_changed();

        assert!(rhythm.starts(ms(111)).unwrap() > ms(118));

        rhythm.hurries(Haste::AtOnce);

        assert_eq!(rhythm.starts(ms(112)), Some(ms(112)));

        rhythm.begins(ms(112), Haste::AtOnce);

        assert_eq!(rhythm.was_shown(ms(113)), Some(Haste::AtOnce));

        rhythm.hurries(Haste::AtTheBeat);

        assert_eq!(rhythm.next_beat(ms(114)), ms(120));
    }

    #[test]
    fn what_can_wait_does_so_even_beside_a_picture_in_haste() {
        let mut rhythm = rhythm();

        rhythm.hurries(Haste::AtOnce);
        rhythm.starts(ms(100));
        rhythm.begins(ms(100), Haste::AtTheBeat);
        rhythm.was_shown(ms(110));
        rhythm.has_changed_a_little();

        assert!(rhythm.starts(ms(111)).unwrap() > ms(118));

        rhythm.has_changed();

        assert_eq!(rhythm.starts(ms(112)), Some(ms(112)));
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
        rhythm.begins(ms(100), Haste::AtTheBeat);
        rhythm.was_taken_away();

        assert_eq!(rhythm.was_shown(ms(110)), None);
        assert_eq!(rhythm.starts(ms(200)), Some(ms(200)));
    }
}
