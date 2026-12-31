use std::{collections::VecDeque, time::Duration};

use crate::refresh::Refresh;

const REMEMBERED: usize = 32;
const MARGIN: Duration = Duration::from_micros(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub starts: Duration,
    pub shown: Duration,
}

#[derive(Clone, Debug)]
pub struct Clock {
    refresh: Refresh,
    last_shown: Option<Duration>,
    costs: VecDeque<Duration>,
}

impl Clock {
    pub const fn new(refresh: Refresh) -> Self {
        Self {
            refresh,
            last_shown: None,
            costs: VecDeque::new(),
        }
    }

    pub const fn turns_to(&mut self, refresh: Refresh) {
        self.refresh = refresh;
    }

    pub fn next_at_leisure(&self, now: Duration) -> Frame {
        let next = self.next(now);

        match (self.refresh, self.last_shown) {
            (Refresh::Variable { longest, .. }, Some(last)) => {
                let waits = (last + longest).saturating_sub(next.shown);

                Frame {
                    starts: next.starts + waits,
                    shown: next.shown + waits,
                }
            }

            _ => next,
        }
    }

    pub const fn was_shown(&mut self, at: Duration) {
        self.last_shown = Some(at);
    }

    pub const fn has_been_shown(&self) -> bool {
        self.last_shown.is_some()
    }

    pub fn was_drawn_in(&mut self, cost: Duration) {
        if self.costs.len() == REMEMBERED {
            self.costs.pop_front();
        }

        self.costs.push_back(cost);
    }

    pub fn next(&self, now: Duration) -> Frame {
        let lead = self.costs.iter().max().copied().unwrap_or_default() + MARGIN;
        let ready = now + lead;

        let shown = match (self.refresh, self.last_shown) {
            (_, None) => ready,
            (Refresh::Fixed { period }, Some(last)) => next_beat(last, period, ready),
            (Refresh::Variable { shortest, .. }, Some(last)) => ready.max(last + shortest),
        };

        Frame {
            starts: shown - lead,
            shown,
        }
    }
}

fn next_beat(last: Duration, period: Duration, ready: Duration) -> Duration {
    let beats = ready
        .saturating_sub(last)
        .as_nanos()
        .div_ceil(period.as_nanos())
        .max(1);

    last + period.saturating_mul(u32::try_from(beats).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Clock, Frame, MARGIN};
    use crate::refresh::Refresh;

    const fn ms(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    fn clock(refresh: Refresh) -> Clock {
        let mut clock = Clock::new(refresh);

        clock.was_shown(ms(1000));
        clock.was_drawn_in(ms(2));
        clock
    }

    #[test]
    fn a_frame_starts_as_late_as_it_can_and_still_makes_the_next_beat() {
        let clock = clock(Refresh::Fixed { period: ms(10) });

        assert_eq!(
            clock.next(ms(1001)),
            Frame {
                starts: ms(1008) - MARGIN,
                shown: ms(1010),
            }
        );
    }

    #[test]
    fn a_frame_too_late_for_a_beat_waits_for_the_one_after() {
        let clock = clock(Refresh::Fixed { period: ms(10) });

        assert_eq!(clock.next(ms(1009)).shown, ms(1020));
        assert_eq!(clock.next(ms(1055)).shown, ms(1060));
    }

    #[test]
    fn a_variable_refresh_shows_a_frame_once_it_is_ready_and_never_too_soon() {
        let clock = clock(Refresh::Variable {
            shortest: ms(5),
            longest: ms(20),
        });

        assert_eq!(clock.next(ms(1001)).shown, ms(1005));
        assert_eq!(clock.next(ms(1009)).shown, ms(1011) + MARGIN);
    }

    #[test]
    fn what_can_wait_is_shown_with_a_frame_or_once_the_panel_wants_one() {
        let variable = clock(Refresh::Variable {
            shortest: ms(5),
            longest: ms(20),
        });
        let fixed = clock(Refresh::Fixed { period: ms(10) });

        assert_eq!(variable.next_at_leisure(ms(1001)).shown, ms(1020));
        assert_eq!(variable.next_at_leisure(ms(1100)), variable.next(ms(1100)));
        assert_eq!(fixed.next_at_leisure(ms(1001)), fixed.next(ms(1001)));
    }

    #[test]
    fn a_clock_goes_on_from_what_was_shown_last_once_it_varies() {
        let mut clock = clock(Refresh::Fixed { period: ms(10) });

        clock.turns_to(Refresh::Variable {
            shortest: ms(5),
            longest: ms(20),
        });

        assert_eq!(clock.next(ms(1001)).shown, ms(1005));
    }

    #[test]
    fn one_slow_frame_makes_the_next_ones_start_sooner() {
        let mut clock = clock(Refresh::Fixed { period: ms(10) });

        clock.was_drawn_in(ms(6));
        clock.was_drawn_in(ms(1));

        assert_eq!(clock.next(ms(1001)).starts, ms(1004) - MARGIN);
    }
}
