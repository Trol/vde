use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::part::Importance;

const REMEMBERED_FOR: Duration = Duration::from_secs(60);
const FIRST_DELAY: Duration = Duration::from_millis(100);
const LONGEST_DELAY: Duration = Duration::from_secs(30);
const VITAL_FAILURES: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Again { after: Duration },
    GiveUp,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Restarts {
    failures: VecDeque<Instant>,
}

impl Restarts {
    pub(crate) fn failed(&mut self, now: Instant, importance: Importance) -> Verdict {
        while self
            .failures
            .front()
            .is_some_and(|failure| now.duration_since(*failure) > REMEMBERED_FOR)
        {
            self.failures.pop_front();
        }

        let earlier = self.failures.len();

        self.failures.push_back(now);

        if importance == Importance::Vital && self.failures.len() >= VITAL_FAILURES {
            return Verdict::GiveUp;
        }

        Verdict::Again {
            after: delay_after(earlier),
        }
    }
}

fn delay_after(earlier: usize) -> Duration {
    u32::try_from(earlier)
        .ok()
        .and_then(|earlier| 2_u32.checked_pow(earlier))
        .and_then(|times| FIRST_DELAY.checked_mul(times))
        .map_or(LONGEST_DELAY, |delay| delay.min(LONGEST_DELAY))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{FIRST_DELAY, LONGEST_DELAY, REMEMBERED_FOR, Restarts, VITAL_FAILURES, Verdict};
    use crate::part::Importance;

    #[test]
    fn a_replaceable_part_is_started_again_for_ever_and_ever_more_slowly() {
        let now = Instant::now();
        let mut restarts = Restarts::default();
        let mut longest_so_far = Duration::ZERO;

        for _ in 0..100 {
            let Verdict::Again { after } = restarts.failed(now, Importance::Replaceable) else {
                panic!("a replaceable part was given up");
            };

            assert!(after >= longest_so_far);
            assert!(after <= LONGEST_DELAY);

            longest_so_far = after;
        }

        assert_eq!(longest_so_far, LONGEST_DELAY);
    }

    #[test]
    fn a_vital_part_is_given_up_once_it_failed_too_often_in_a_minute() {
        let now = Instant::now();
        let mut restarts = Restarts::default();

        for _ in 1..VITAL_FAILURES {
            assert!(matches!(
                restarts.failed(now, Importance::Vital),
                Verdict::Again { .. }
            ));
        }

        assert_eq!(restarts.failed(now, Importance::Vital), Verdict::GiveUp);
    }

    #[test]
    fn failures_long_past_are_forgotten() {
        let now = Instant::now();
        let much_later = now + REMEMBERED_FOR + Duration::from_secs(1);
        let mut restarts = Restarts::default();

        for _ in 1..VITAL_FAILURES {
            restarts.failed(now, Importance::Vital);
        }

        assert_eq!(
            restarts.failed(much_later, Importance::Vital),
            Verdict::Again { after: FIRST_DELAY }
        );
    }
}
