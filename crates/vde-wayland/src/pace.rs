use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default)]
pub struct Pace {
    apart: Duration,
    due: Option<Instant>,
}

impl Pace {
    pub fn of(at_most_a_second: Option<u32>) -> Self {
        Self {
            apart: at_most_a_second
                .filter(|count| *count > 0)
                .map_or(Duration::ZERO, |count| Duration::from_secs(1) / count),
            due: None,
        }
    }

    pub fn saw_one(&mut self, at: Instant) {
        let next = match self.due {
            Some(due) if at < due + self.apart => due,
            _ => at,
        };

        self.due = Some(next + self.apart);
    }

    pub fn asks_in(&self, now: Instant) -> Duration {
        const ASKS_EARLY_BY: f32 = 0.45;

        self.due.map_or(Duration::ZERO, |due| {
            due.saturating_duration_since(now + self.apart.mul_f32(ASKS_EARLY_BY))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::Pace;

    const fn us(count: u64) -> Duration {
        Duration::from_micros(count)
    }

    fn seen_on_a_screen(refresh: f64, at_most: u32, drawn_before: Duration) -> Vec<Duration> {
        const LASTS: f64 = 10.0;
        const COPYING: Duration = us(1500);

        let began = Instant::now();
        let beat = Duration::from_secs_f64(refresh.recip());
        let mut pace = Pace::of(Some(at_most));
        let mut ready = began;
        let mut seen = Vec::new();

        for count in 1..(refresh * LASTS) as u32 {
            let shown = began + beat * count;
            let drawn = shown.checked_sub(drawn_before).unwrap();
            let asked = ready + pace.asks_in(ready);

            if asked <= drawn {
                pace.saw_one(shown);
                ready = drawn + COPYING;
                seen.push(shown - began);
            }
        }

        seen
    }

    #[test]
    fn a_film_has_as_many_pictures_as_were_asked_for_whatever_the_screen_goes_at() {
        const RATES: [f64; 9] = [59.95, 60.0, 75.0, 100.0, 119.88, 144.0, 165.0, 180.0, 240.0];

        for refresh in RATES {
            for at_most in [30, 60] {
                for before in [us(300), us(2000), us(4000)] {
                    let seen = seen_on_a_screen(refresh, at_most, before);
                    let rate = seen.len() as f64 / 10.0;
                    let wished = refresh.min(at_most.into());
                    let longest = seen.windows(2).map(|two| two[1] - two[0]).max().unwrap();

                    assert!(
                        (rate - wished).abs() < 0.5,
                        "{refresh} Hz, at most {at_most}, drawn {before:?} before: {rate}"
                    );
                    assert!(
                        longest.as_secs_f64() < 1.0 / f64::from(at_most) + 1.05 / refresh,
                        "{refresh} Hz, at most {at_most}, drawn {before:?} before: {longest:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_quick_film_takes_every_picture_of_a_quick_screen() {
        for refresh in [60.0, 144.0, 180.0, 240.0] {
            let seen = seen_on_a_screen(refresh, 240, us(1000));

            assert!(
                seen.len() as f64 > refresh * 10.0 - 3.0,
                "{refresh}: {}",
                seen.len()
            );
        }
    }

    #[test]
    fn what_changes_after_a_rest_is_seen_at_once_and_not_hurried_after() {
        let began = Instant::now();
        let mut pace = Pace::of(Some(60));

        pace.saw_one(began);
        pace.saw_one(began + Duration::from_secs(3));

        let after = began + Duration::from_secs(3);

        assert!(pace.asks_in(after) > us(8000));
        assert_eq!(pace.asks_in(after + us(16_700)), Duration::ZERO);
    }

    #[test]
    fn a_film_without_a_wish_asks_at_once() {
        let mut pace = Pace::of(None);
        let now = Instant::now();

        pace.saw_one(now);

        assert_eq!(pace.asks_in(now), Duration::ZERO);
    }
}
