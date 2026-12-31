use std::{collections::VecDeque, time::Duration};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    #[default]
    Even,
    Grows,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    pub speed: f64,
    pub pace: Pace,
    pub scrolls_naturally: bool,
    pub scroll_speed: f64,
    pub is_left_handed: bool,
    pub scrolls_with_the_middle_held: bool,
}

impl Default for Manner {
    fn default() -> Self {
        Self {
            speed: 0.0,
            pace: Pace::Even,
            scrolls_naturally: false,
            scroll_speed: 1.0,
            is_left_handed: false,
            scrolls_with_the_middle_held: false,
        }
    }
}

impl Manner {
    pub fn button(&self, code: u16) -> u16 {
        const LEFT: u16 = 0x110;
        const RIGHT: u16 = 0x111;

        match code {
            LEFT if self.is_left_handed => RIGHT,
            RIGHT if self.is_left_handed => LEFT,
            _ => code,
        }
    }

    pub fn scrolled(&self, by: f64) -> f64 {
        let along = if self.scrolls_naturally { -by } else { by };
        let speed = if self.scroll_speed.is_finite() {
            self.scroll_speed
        } else {
            1.0
        };

        along * speed
    }
}

#[derive(Clone, Debug, Default)]
pub struct Haste {
    lately: VecDeque<(Duration, f64)>,
}

impl Haste {
    pub fn after(&mut self, distance: f64, at: Duration) -> f64 {
        const LATELY: Duration = Duration::from_millis(40);
        const SHORTEST: Duration = Duration::from_millis(1);
        const USUAL_STEP: Duration = Duration::from_millis(8);

        while self
            .lately
            .front()
            .is_some_and(|(then, _)| at.saturating_sub(*then) > LATELY)
        {
            self.lately.pop_front();
        }

        self.lately.push_back((at, distance));

        let covered: f64 = self.lately.iter().map(|(_, distance)| distance).sum();
        let first = self.lately.front().map_or(at, |(then, _)| *then);
        let span = if self.lately.len() == 1 {
            USUAL_STEP
        } else {
            at.saturating_sub(first).max(SHORTEST)
        };

        covered / (span.as_secs_f64() * 1000.0)
    }

    pub fn forget(&mut self) {
        self.lately.clear();
    }
}

pub fn mouse_factor(manner: &Manner, counts_per_ms: f64) -> f64 {
    const CREEPS_BELOW: f64 = 0.07;
    const USUAL_THRESHOLD: f64 = 0.4;
    const LOWEST_THRESHOLD: f64 = 0.2;

    let speed = if manner.speed.is_finite() {
        manner.speed.clamp(-1.0, 1.0)
    } else {
        0.0
    };

    match manner.pace {
        Pace::Even => (1.0 + speed).max(0.05),

        Pace::Grows => {
            let threshold = (USUAL_THRESHOLD - speed * 0.25).max(LOWEST_THRESHOLD);
            let most = 2.0 + speed * 1.5;
            let incline = 1.1 + speed * 0.75;

            let factor = if counts_per_ms < CREEPS_BELOW {
                10.0 * counts_per_ms + 0.3
            } else if counts_per_ms < threshold {
                1.0
            } else {
                1.0 + incline * (counts_per_ms - threshold)
            };

            factor.min(most.max(0.3))
        }
    }
}

pub fn touchpad_factor(manner: &Manner, mm_per_s: f64) -> f64 {
    const BASE: f64 = 0.9;
    const CREEPS_BELOW: f64 = 7.0;
    const USUAL_THRESHOLD: f64 = 130.0;

    let speed = if manner.speed.is_finite() {
        manner.speed.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let whole = 2.0_f64.powf(speed);

    if manner.pace == Pace::Even {
        return whole;
    }

    let threshold = USUAL_THRESHOLD * (1.0 - speed * 0.3);
    let factor = if mm_per_s < CREEPS_BELOW {
        (0.1 * mm_per_s + 0.3).min(BASE)
    } else if mm_per_s < threshold {
        BASE
    } else {
        (BASE + 0.0025 * (mm_per_s - threshold)).min(2.5)
    };

    factor * whole
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Haste, Manner, Pace, mouse_factor, touchpad_factor};

    const fn ms(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    #[test]
    fn an_even_pointer_goes_as_far_however_fast_the_hand_is() {
        let slower = Manner {
            speed: -0.5,
            ..Manner::default()
        };

        for haste in [0.01, 0.5, 20.0] {
            assert_eq!(mouse_factor(&Manner::default(), haste), 1.0);
            assert_eq!(mouse_factor(&slower, haste), 0.5);
        }
    }

    #[test]
    fn a_growing_pointer_never_gets_slower_with_haste() {
        for speed in [-1.0, -0.3, 0.0, 0.8, 1.0] {
            let manner = Manner {
                speed,
                pace: Pace::Grows,
                ..Manner::default()
            };
            let steps = |factor: fn(&Manner, f64) -> f64, up_to: f64| {
                let factors: Vec<f64> = (0..200)
                    .map(|step| factor(&manner, f64::from(step) / 200.0 * up_to))
                    .collect();

                assert!(factors.iter().all(|factor| *factor > 0.0 && *factor < 6.0));
                assert!(factors.is_sorted(), "{speed} {factors:?}");
            };

            steps(touchpad_factor, 600.0);

            if speed >= -0.5 {
                steps(mouse_factor, 5.0);
            }
        }
    }

    #[test]
    fn haste_is_what_was_covered_lately() {
        let mut haste = Haste::default();

        haste.after(1.0, ms(1000));

        for step in 1..=10 {
            haste.after(4.0, ms(1000 + step * 2));
        }

        let now = haste.after(4.0, ms(1022));

        assert!((now - 45.0 / 22.0).abs() < 0.01, "{now}");
        assert!((haste.after(8.0, ms(5000)) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_speed_that_is_no_number_counts_as_the_usual() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let manner = Manner {
                speed: bad,
                scroll_speed: bad,
                ..Manner::default()
            };

            assert_eq!(mouse_factor(&manner, 0.5), 1.0);
            assert_eq!(touchpad_factor(&manner, 50.0), 1.0);
            assert_eq!(manner.scrolled(2.0), 2.0);
        }
    }
}
