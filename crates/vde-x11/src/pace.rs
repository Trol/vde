use std::time::{Duration, Instant};

use crate::manager::Area;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub to: Area,
    pub drawn_at: Option<i64>,
}

#[derive(Debug)]
pub struct Pace {
    value: i64,
    sent: Area,
    held: Option<Area>,
    until: Option<Instant>,
    patience: Duration,
    is_stalled: bool,
}

impl Pace {
    pub const fn from(value: i64, lies: Area) -> Self {
        Self::over(value, lies, Duration::from_millis(500))
    }

    pub const fn by_frames(lies: Area) -> Self {
        Self::over(0, lies, Duration::from_millis(200))
    }

    const fn over(value: i64, lies: Area, patience: Duration) -> Self {
        Self {
            value,
            sent: lies,
            held: None,
            until: None,
            patience,
            is_stalled: false,
        }
    }

    pub fn wanted(&self) -> Area {
        self.held.unwrap_or(self.sent)
    }

    pub const fn due(&self) -> Option<Instant> {
        self.until
    }

    pub fn goes_to(&mut self, to: Area, now: Instant) -> Option<Step> {
        let is_as_large = (to.width, to.height) == (self.sent.width, self.sent.height);

        if !is_as_large && self.until.is_some() {
            self.held = Some(to);
            return None;
        }

        self.held = None;
        self.sent = to;

        let drawn_at = (!is_as_large && !self.is_stalled).then(|| {
            self.value = self.value.wrapping_add(1);
            self.until = Some(now + self.patience);
            self.value
        });

        Some(Step { to, drawn_at })
    }

    pub fn is_drawn(&mut self, counted: i64, now: Instant) -> Option<Option<Step>> {
        if counted < self.value || (self.until.is_none() && !self.is_stalled) {
            return None;
        }

        self.is_stalled = false;
        Some(self.goes_on(now))
    }

    pub fn is_presented(&mut self, now: Instant) -> Option<Option<Step>> {
        self.is_drawn(self.value, now)
    }

    pub fn gives_up(&mut self, now: Instant) -> Option<Option<Step>> {
        self.until.filter(|until| *until <= now)?;

        self.is_stalled = true;
        Some(self.goes_on(now))
    }

    fn goes_on(&mut self, now: Instant) -> Option<Step> {
        self.until = None;
        self.held.take().and_then(|held| self.goes_to(held, now))
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Pace, Step};
    use crate::manager::Area;

    const fn wide(width: u32) -> Area {
        Area {
            x: 0,
            y: 0,
            width,
            height: 100,
        }
    }

    const fn step(to: Area, drawn_at: Option<i64>) -> Step {
        Step { to, drawn_at }
    }

    #[test]
    fn a_size_waits_until_the_one_before_it_is_drawn_and_only_the_last_is_kept() {
        let now = Instant::now();
        let mut pace = Pace::from(7, wide(100));

        assert_eq!(pace.goes_to(wide(110), now), Some(step(wide(110), Some(8))));
        assert_eq!(pace.goes_to(wide(120), now), None);
        assert_eq!(pace.goes_to(wide(130), now), None);
        assert_eq!(pace.wanted(), wide(130));
        assert_eq!(pace.is_drawn(7, now), None);
        assert_eq!(pace.is_drawn(8, now), Some(Some(step(wide(130), Some(9)))));
        assert_eq!(pace.is_drawn(9, now), Some(None));
        assert_eq!(pace.is_drawn(9, now), None);
        assert_eq!(pace.due(), None);
    }

    #[test]
    fn a_window_that_only_moves_is_not_waited_for() {
        let now = Instant::now();
        let moved = Area { x: 5, ..wide(100) };
        let mut pace = Pace::from(0, wide(100));

        assert_eq!(pace.goes_to(moved, now), Some(step(moved, None)));
        assert_eq!(pace.due(), None);
    }

    #[test]
    fn a_program_that_hangs_is_not_waited_for_again_until_it_draws() {
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        let mut pace = Pace::from(0, wide(100));

        pace.goes_to(wide(110), now);
        pace.goes_to(wide(120), now);

        assert_eq!(pace.gives_up(now), None);
        assert_eq!(pace.gives_up(later), Some(Some(step(wide(120), None))));
        assert_eq!(pace.goes_to(wide(130), later), Some(step(wide(130), None)));
        assert_eq!(pace.due(), None);
        assert_eq!(pace.is_drawn(1, later), Some(None));
        assert_eq!(
            pace.goes_to(wide(140), later),
            Some(step(wide(140), Some(2)))
        );
    }

    #[test]
    fn a_window_that_only_shows_its_frames_is_waited_for_a_shorter_time() {
        let now = Instant::now();
        let mut pace = Pace::by_frames(wide(100));

        pace.goes_to(wide(110), now);
        pace.goes_to(wide(120), now);

        assert_eq!(pace.is_presented(now), Some(Some(step(wide(120), Some(2)))));
        assert_eq!(pace.gives_up(now + Duration::from_millis(200)), Some(None));
        assert_eq!(pace.is_presented(now), Some(None));
        assert_eq!(pace.is_presented(now), None);
    }
}
