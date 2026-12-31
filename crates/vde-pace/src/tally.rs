use std::{collections::VecDeque, time::Duration};

use crate::refresh::Refresh;

const CHANGED_NOTHING_AFTER: Duration = Duration::from_millis(100);
const INPUTS_AT_MOST: usize = 1024;
const SAMPLES_AT_MOST: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Underway {
    pub began: Duration,
    pub beat: Option<Duration>,
    pub refresh: Refresh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    pub least: Duration,
    pub middle: Duration,
    pub ninety_fifth: Duration,
    pub most: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub last_shown: Duration,
    pub refresh: Refresh,
    pub frames: u64,
    pub missed: u64,
    pub answered: u64,
    pub latency: Option<Spread>,
    pub cost: Option<Spread>,
}

#[derive(Clone, Copy, Debug)]
struct Heard {
    at: Duration,
    heard: Duration,
}

#[derive(Debug, Default)]
struct Samples {
    kept: VecDeque<Duration>,
    bounds: Option<(Duration, Duration)>,
}

#[derive(Clone, Copy, Debug)]
struct Counted {
    since: Duration,
    last_shown: Duration,
    refresh: Refresh,
    frames: u64,
    missed: u64,
    answered: u64,
}

#[derive(Debug, Default)]
pub struct Tally {
    waiting: VecDeque<Heard>,
    counted: Option<Counted>,
    latencies: Samples,
    costs: Samples,
}

impl Samples {
    fn take(&mut self, sample: Duration) {
        if self.kept.len() == SAMPLES_AT_MOST {
            self.kept.pop_front();
        }

        self.kept.push_back(sample);

        let (least, most) = self.bounds.unwrap_or((sample, sample));

        self.bounds = Some((least.min(sample), most.max(sample)));
    }

    fn spread(&mut self) -> Option<Spread> {
        let (least, most) = self.bounds.take()?;
        let mut sorted: Vec<Duration> = self.kept.drain(..).collect();

        sorted.sort_unstable();

        let at = |hundredths: usize| {
            let place = (sorted.len() * hundredths).div_ceil(100).saturating_sub(1);

            sorted.get(place).copied().unwrap_or(most)
        };

        Some(Spread {
            least,
            middle: at(50),
            ninety_fifth: at(95),
            most,
        })
    }
}

impl Tally {
    pub fn heard(&mut self, at: Duration, heard: Duration) {
        if self.waiting.len() == INPUTS_AT_MOST {
            self.waiting.pop_front();
        }

        self.waiting.push_back(Heard { at, heard });
    }

    pub fn was_shown(&mut self, frame: Underway, at: Duration) {
        let (answered, oldest) = self.answered_by(frame.began);
        let counted = self.counted.get_or_insert(Counted {
            since: at,
            last_shown: at,
            refresh: frame.refresh,
            frames: 0,
            missed: 0,
            answered: 0,
        });

        counted.last_shown = at;
        counted.refresh = frame.refresh;
        counted.frames += 1;
        counted.answered += answered;
        counted.missed += frame.beat.map_or(0, |beat| {
            beats_missed(at.saturating_sub(beat), frame.refresh)
        });

        if let Some(oldest) = oldest {
            self.latencies.take(at.saturating_sub(oldest));
        }
    }

    pub fn was_drawn_in(&mut self, cost: Duration) {
        self.costs.take(cost);
    }

    pub fn since(&self) -> Option<Duration> {
        self.counted.map(|counted| counted.since)
    }

    pub fn summed(&mut self) -> Option<Summary> {
        let Counted {
            since: _,
            last_shown,
            refresh,
            frames,
            missed,
            answered,
        } = self.counted.take()?;

        Some(Summary {
            last_shown,
            refresh,
            frames,
            missed,
            answered,
            latency: self.latencies.spread(),
            cost: self.costs.spread(),
        })
    }

    fn answered_by(&mut self, began: Duration) -> (u64, Option<Duration>) {
        let mut answered = 0;
        let mut oldest: Option<Duration> = None;

        while let Some(input) = self.waiting.pop_front_if(|input| input.heard <= began) {
            if began.saturating_sub(input.at) > CHANGED_NOTHING_AFTER {
                continue;
            }

            answered += 1;
            oldest = Some(oldest.map_or(input.at, |oldest| oldest.min(input.at)));
        }

        (answered, oldest)
    }
}

fn beats_missed(late: Duration, refresh: Refresh) -> u64 {
    let period = match refresh {
        Refresh::Fixed { period } => period,
        Refresh::Variable { shortest, .. } => shortest,
    };

    if late <= period / 2 {
        return 0;
    }

    let beats = (late + period / 2).as_nanos() / period.as_nanos().max(1);

    u64::try_from(beats).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{INPUTS_AT_MOST, SAMPLES_AT_MOST, Spread, Tally, Underway};
    use crate::refresh::Refresh;

    const fn ms(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    const FIXED: Refresh = Refresh::Fixed { period: ms(10) };

    fn frame(began: u64) -> Underway {
        Underway {
            began: ms(began),
            beat: None,
            refresh: FIXED,
        }
    }

    fn planned(beat: u64, refresh: Refresh) -> Underway {
        Underway {
            began: ms(beat - 2),
            beat: Some(ms(beat)),
            refresh,
        }
    }

    fn flat(value: u64) -> Option<Spread> {
        Some(Spread {
            least: ms(value),
            middle: ms(value),
            ninety_fifth: ms(value),
            most: ms(value),
        })
    }

    #[test]
    fn the_least_the_middle_the_95th_and_the_most_of_what_was_taken_are_told() {
        let mut tally = Tally::default();

        for cost in (1..=100).rev() {
            tally.was_drawn_in(ms(cost));
        }

        tally.was_shown(frame(0), ms(5));

        let summary = tally.summed().unwrap();

        assert_eq!(
            summary.cost,
            Some(Spread {
                least: ms(1),
                middle: ms(50),
                ninety_fifth: ms(95),
                most: ms(100),
            })
        );
        assert_eq!(summary.latency, None);
    }

    #[test]
    fn a_tally_starts_anew_once_it_was_summed() {
        let mut tally = Tally::default();

        assert_eq!(tally.summed(), None);

        tally.heard(ms(1), ms(1));
        tally.was_drawn_in(ms(3));
        tally.was_shown(planned(100, FIXED), ms(130));

        assert_eq!(tally.since(), Some(ms(130)));
        assert_eq!(tally.summed().unwrap().missed, 3);
        assert_eq!(tally.since(), None);
        assert_eq!(tally.summed(), None);

        tally.was_shown(frame(200), ms(205));

        let summary = tally.summed().unwrap();

        assert_eq!(
            (summary.frames, summary.missed, summary.answered),
            (1, 0, 0)
        );
        assert_eq!((summary.latency, summary.cost), (None, None));
    }

    #[test]
    fn what_a_tally_holds_is_bounded_and_the_ends_are_still_exact() {
        let mut tally = Tally::default();
        let many = u64::try_from(SAMPLES_AT_MOST).unwrap() * 3;

        for input in 0..many {
            tally.heard(ms(input), ms(input));
            tally.was_drawn_in(ms(input));
        }

        assert_eq!(tally.waiting.len(), INPUTS_AT_MOST);
        assert_eq!(tally.costs.kept.len(), SAMPLES_AT_MOST);

        tally.was_shown(frame(many), ms(many));

        let cost = tally.summed().unwrap().cost.unwrap();

        assert_eq!((cost.least, cost.most), (ms(0), ms(many - 1)));
    }

    #[test]
    fn a_frame_shown_on_time_or_less_than_half_a_period_late_misses_nothing() {
        for late in [0, 4, 5] {
            let mut tally = Tally::default();

            tally.was_shown(planned(100, FIXED), ms(100 + late));

            assert_eq!(tally.summed().unwrap().missed, 0, "{late}");
        }
    }

    #[test]
    fn a_late_frame_misses_as_many_beats_as_it_is_late_rounded() {
        for (late, missed) in [(6, 1), (10, 1), (14, 1), (16, 2), (30, 3), (36, 4)] {
            let mut tally = Tally::default();

            tally.was_shown(planned(100, FIXED), ms(100 + late));

            assert_eq!(tally.summed().unwrap().missed, missed, "{late}");
        }
    }

    #[test]
    fn where_the_refresh_varies_a_beat_is_the_shortest_period() {
        let mut tally = Tally::default();
        let variable = Refresh::Variable {
            shortest: ms(4),
            longest: ms(20),
        };

        tally.was_shown(planned(100, variable), ms(112));

        assert_eq!(tally.summed().unwrap().missed, 3);
    }

    #[test]
    fn latency_runs_from_the_oldest_input_the_frame_answers() {
        let mut tally = Tally::default();

        tally.heard(ms(12), ms(15));
        tally.heard(ms(10), ms(16));
        tally.heard(ms(14), ms(17));
        tally.was_shown(frame(20), ms(30));

        let summary = tally.summed().unwrap();

        assert_eq!(summary.answered, 3);
        assert_eq!(summary.latency, flat(20));
    }

    #[test]
    fn an_input_heard_while_a_frame_is_under_way_belongs_to_the_next_one() {
        let mut tally = Tally::default();

        tally.heard(ms(10), ms(10));
        tally.heard(ms(22), ms(22));
        tally.was_shown(frame(20), ms(30));

        assert_eq!(tally.summed().unwrap().answered, 1);

        tally.was_shown(frame(31), ms(40));

        let summary = tally.summed().unwrap();

        assert_eq!(summary.answered, 1);
        assert_eq!(summary.latency, flat(18));
    }

    #[test]
    fn an_input_no_frame_begins_for_within_a_tenth_of_a_second_is_never_counted() {
        let mut tally = Tally::default();

        tally.heard(ms(10), ms(10));
        tally.heard(ms(50), ms(50));
        tally.was_shown(frame(111), ms(120));

        let summary = tally.summed().unwrap();

        assert_eq!(summary.answered, 1);
        assert_eq!(summary.latency, flat(70));

        tally.heard(ms(200), ms(200));
        tally.was_shown(frame(301), ms(310));

        let summary = tally.summed().unwrap();

        assert_eq!((summary.answered, summary.latency), (0, None));
    }
}
