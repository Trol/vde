use std::time::Duration;

use vde_pace::{Clock, Frame, Refresh, Underway};

use crate::shell::Haste;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Stale {
        can_wait: bool,
    },
    Planned {
        frame: Frame,
        can_wait: bool,
    },
    Awaited {
        shown: Duration,
        haste: Haste,
        frame: Underway,
        counted_from: Duration,
        is_done: bool,
    },
    Fresh,
}

pub struct Rhythm {
    refresh: Refresh,
    haste: Haste,
    clock: Clock,
    step: Step,
    began: Option<Duration>,
    cost: Option<Duration>,
    missed: Option<Step>,
}

impl Rhythm {
    pub const fn new(refresh: Refresh, blank: Duration) -> Self {
        Self {
            refresh,
            haste: Haste::AtTheBeat,
            clock: Clock::new(refresh, blank),
            step: Step::Stale { can_wait: false },
            began: None,
            cost: None,
            missed: None,
        }
    }

    pub fn is_at_rest(&self) -> bool {
        self.step == Step::Fresh
    }

    pub fn is_in_haste(&self) -> bool {
        self.haste == Haste::AtOnce
    }

    pub const fn varies(&self) -> bool {
        self.refresh.varies()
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

    pub fn draws(&mut self) {
        if self.clock.expects_to_draw() {
            return;
        }

        self.clock.draws();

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
        let beat = match self.step {
            Step::Planned {
                frame,
                can_wait: false,
            } if self.haste == Haste::AtTheBeat
                && haste == Haste::AtTheBeat
                && self.clock.has_been_shown() =>
            {
                Some(frame.shown)
            }

            _ => None,
        };

        self.began = Some(now);
        self.cost = None;
        self.step = Step::Awaited {
            shown: self.next_beat(now),
            haste,
            frame: Underway {
                began: now,
                beat,
                refresh: self.refresh,
            },
            counted_from: now,
            is_done: false,
        };
    }

    pub const fn was_done(&mut self, now: Duration) {
        if let Step::Awaited {
            counted_from,
            is_done: is_done @ false,
            ..
        } = &mut self.step
        {
            *counted_from = now;
            *is_done = true;
        }
    }

    pub fn is_overdue_at(&self, comes_within: Option<Duration>) -> Option<Duration> {
        match self.step {
            Step::Awaited { counted_from, .. } => comes_within.map(|within| counted_from + within),
            Step::Fresh | Step::Stale { .. } | Step::Planned { .. } => None,
        }
    }

    pub fn was_never_shown(
        &mut self,
        comes_within: Option<Duration>,
        now: Duration,
        is_done_by_now: impl FnOnce() -> bool,
    ) -> bool {
        let is_overdue = self.is_overdue_at(comes_within).is_some_and(|at| at <= now);

        let Step::Awaited {
            counted_from,
            is_done,
            ..
        } = &mut self.step
        else {
            return false;
        };

        if !is_overdue {
            return false;
        }

        let was_done = *is_done;

        *counted_from = now;
        *is_done = was_done || is_done_by_now();
        was_done
    }

    pub const fn under_way(&self) -> Option<Underway> {
        match self.step {
            Step::Awaited { frame, .. } => Some(frame),
            Step::Fresh | Step::Stale { .. } | Step::Planned { .. } => None,
        }
    }

    pub const fn had_nothing_to_show(&mut self) {
        self.step = Step::Fresh;
    }

    pub const fn had_a_failed_frame(&mut self) {
        if let Step::Planned { .. } = self.step {
            self.step = Step::Stale { can_wait: false };
        }
    }

    pub fn was_drawn(&mut self, now: Duration) -> Option<Duration> {
        let cost = now.saturating_sub(self.began.take()?);

        self.clock.was_drawn_in(cost);
        self.cost = Some(cost);
        Some(cost)
    }

    pub fn was_passed(&mut self, now: Duration) {
        if let Some(began) = self.began.take() {
            let cost = now.saturating_sub(began);

            self.clock.was_passed_in(cost);
            self.cost = Some(cost);
        }
    }

    pub fn was_shown(&mut self, at: Duration) -> Option<Haste> {
        let Step::Awaited { haste, frame, .. } = self.step else {
            return None;
        };

        if haste == Haste::AtTheBeat || self.refresh.varies() {
            self.clock.was_shown(at);
        }

        if let (Some(beat), Some(cost)) = (frame.beat, self.cost) {
            self.clock.was_aimed_at(beat, frame.began + cost, at);
        }

        self.step = self.missed.take().unwrap_or(Step::Fresh);
        Some(haste)
    }

    pub fn was_taken_away(&mut self) {
        *self = Self {
            haste: self.haste,
            ..Self::new(self.refresh, self.clock.blank())
        };
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vde_pace::{Refresh, Summary, Tally};

    use super::Rhythm;
    use crate::shell::Haste;

    const fn ms(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    fn rhythm() -> Rhythm {
        Rhythm::new(Refresh::Fixed { period: ms(10) }, Duration::ZERO)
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
    fn a_frame_that_failed_is_planned_anew_when_it_is_tried_again() {
        let mut rhythm = rhythm();

        assert_eq!(rhythm.starts(ms(100)), Some(ms(100)));

        rhythm.had_a_failed_frame();

        assert!(!rhythm.is_at_rest());
        assert_eq!(rhythm.starts(ms(700)), Some(ms(700)));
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

    const WITHIN: Option<Duration> = Some(ms(5000));

    fn begun_at(now: u64) -> Rhythm {
        let mut rhythm = rhythm();

        rhythm.starts(ms(now));
        rhythm.begins(ms(now), Haste::AtTheBeat);
        rhythm
    }

    #[test]
    fn a_flip_is_given_up_only_some_seconds_after_its_frame_was_done() {
        let mut rhythm = begun_at(100);

        rhythm.was_done(ms(103));
        rhythm.was_done(ms(900));

        assert_eq!(rhythm.is_overdue_at(WITHIN), Some(ms(5103)));
        assert!(!rhythm.was_never_shown(WITHIN, ms(5102), || true));
        assert!(rhythm.was_never_shown(WITHIN, ms(5103), || true));
    }

    #[test]
    fn a_slow_gpu_is_not_blamed_for_a_flip_that_cannot_come_yet() {
        let mut told = begun_at(100);

        for now in [5100, 10_100, 15_100] {
            assert!(!told.was_never_shown(WITHIN, ms(now), || false));
        }

        told.was_done(ms(18_000));

        assert!(!told.was_never_shown(WITHIN, ms(22_999), || true));
        assert!(told.was_never_shown(WITHIN, ms(23_000), || true));

        let mut looked_at = begun_at(100);

        assert!(!looked_at.was_never_shown(WITHIN, ms(5100), || true));
        assert!(!looked_at.was_never_shown(WITHIN, ms(10_099), || true));
        assert!(looked_at.was_never_shown(WITHIN, ms(10_100), || true));
    }

    #[test]
    fn a_flip_that_came_or_that_nobody_waits_for_is_never_overdue() {
        let mut rhythm = begun_at(100);

        rhythm.was_done(ms(100));
        rhythm.was_shown(ms(4000));

        assert_eq!(rhythm.is_overdue_at(WITHIN), None);
        assert!(!rhythm.was_never_shown(WITHIN, ms(9000), || true));
    }

    #[test]
    fn a_window_that_is_hidden_may_wait_for_its_flip_without_end() {
        let mut rhythm = begun_at(100);

        rhythm.was_done(ms(100));

        assert_eq!(rhythm.is_overdue_at(None), None);
        assert!(!rhythm.was_never_shown(None, ms(3_600_000), || true));
        assert_eq!(rhythm.was_shown(ms(3_600_001)), Some(Haste::AtTheBeat));
    }

    #[test]
    fn a_screen_that_does_not_go_dark_is_looked_at_again_after_as_long() {
        let mut rhythm = begun_at(100);

        rhythm.was_done(ms(100));

        assert!(rhythm.was_never_shown(WITHIN, ms(5100), || true));
        assert_eq!(rhythm.is_overdue_at(WITHIN), Some(ms(10_100)));
        assert!(rhythm.was_never_shown(WITHIN, ms(10_100), || true));
    }

    #[test]
    fn a_late_word_of_a_lost_flip_leaves_the_next_frame_alone() {
        let mut rhythm = begun_at(100);

        rhythm.was_done(ms(100));

        assert!(rhythm.was_never_shown(WITHIN, ms(5100), || true));

        rhythm.was_taken_away();

        assert_eq!(rhythm.was_shown(ms(5101)), None);
        assert_eq!(rhythm.starts(ms(5102)), Some(ms(5102)));

        rhythm.begins(ms(5102), Haste::AtTheBeat);

        assert_eq!(rhythm.was_shown(ms(5110)), Some(Haste::AtTheBeat));
        assert_eq!(rhythm.was_shown(ms(5120)), None);
    }

    fn lit(mut rhythm: Rhythm) -> Rhythm {
        rhythm.starts(ms(100));
        rhythm.begins(ms(100), Haste::AtTheBeat);
        rhythm.was_shown(ms(110));
        rhythm
    }

    fn shown_at(rhythm: &mut Rhythm, begins: u64, haste: Haste, at: u64) -> Summary {
        let mut tally = Tally::default();

        rhythm.begins(ms(begins), haste);

        let frame = rhythm.under_way().unwrap();

        rhythm.was_shown(ms(at));
        tally.was_shown(frame, ms(at));
        tally.summed().unwrap()
    }

    fn missed_by_a_change_at(rhythm: &mut Rhythm, changed: u64, late: u64) -> u64 {
        rhythm.has_changed();

        let starts = rhythm.starts(ms(changed)).unwrap();
        let beat = rhythm.next_beat(starts);
        let begins = u64::try_from(starts.as_millis()).unwrap();
        let shown = u64::try_from(beat.as_millis()).unwrap() + late;

        shown_at(rhythm, begins, Haste::AtTheBeat, shown).missed
    }

    #[test]
    fn a_frame_on_time_misses_nothing_and_a_late_one_what_it_is_late() {
        for (late, missed) in [(0, 0), (10, 1), (30, 3)] {
            let mut rhythm = lit(rhythm());

            assert_eq!(missed_by_a_change_at(&mut rhythm, 111, late), missed);
        }
    }

    #[test]
    fn the_first_frame_of_a_screen_misses_nothing_however_late_it_is() {
        let mut rhythm = rhythm();

        rhythm.starts(ms(100));

        assert_eq!(shown_at(&mut rhythm, 100, Haste::AtTheBeat, 500).missed, 0);

        rhythm.was_taken_away();
        rhythm.starts(ms(600));

        assert_eq!(shown_at(&mut rhythm, 600, Haste::AtTheBeat, 900).missed, 0);
    }

    #[test]
    fn the_time_in_which_nothing_was_to_be_drawn_is_missed_by_nothing() {
        let mut rhythm = lit(rhythm());

        assert_eq!(missed_by_a_change_at(&mut rhythm, 9_003, 0), 0);
    }

    #[test]
    fn a_frame_that_could_wait_misses_nothing() {
        let mut rhythm = lit(rhythm());

        rhythm.has_changed_a_little();
        rhythm.starts(ms(111));

        assert_eq!(shown_at(&mut rhythm, 118, Haste::AtTheBeat, 400).missed, 0);
    }

    #[test]
    fn a_frame_shown_at_once_misses_nothing() {
        for haste in [Haste::AtOnce, Haste::AtTheBeat] {
            let mut rhythm = lit(rhythm());

            rhythm.hurries(Haste::AtOnce);
            rhythm.has_changed();
            rhythm.starts(ms(111));

            assert_eq!(shown_at(&mut rhythm, 111, haste, 150).missed, 0);
        }
    }

    #[test]
    fn where_the_refresh_varies_beats_are_missed_by_the_shortest_period() {
        let variable = Refresh::Variable {
            shortest: ms(5),
            longest: ms(40),
        };
        let mut rhythm = lit(Rhythm::new(variable, Duration::ZERO));

        assert_eq!(missed_by_a_change_at(&mut rhythm, 300, 15), 3);
    }

    #[test]
    fn a_frame_in_which_only_the_pointer_moved_counts_and_costs_nothing() {
        let mut rhythm = lit(rhythm());
        let mut tally = Tally::default();

        tally.heard(ms(111), ms(112));
        rhythm.has_changed_a_little();
        rhythm.starts(ms(112));
        rhythm.begins(ms(118), Haste::AtTheBeat);

        let frame = rhythm.under_way().unwrap();

        rhythm.was_shown(ms(120));
        tally.was_shown(frame, ms(120));

        let summary = tally.summed().unwrap();

        assert_eq!(
            (summary.frames, summary.answered, summary.cost),
            (1, 1, None)
        );
        assert_eq!(summary.latency.unwrap().most, ms(9));
    }

    #[test]
    fn what_a_frame_cost_is_told_once_the_card_is_done_with_it() {
        let mut rhythm = rhythm();

        rhythm.starts(ms(100));
        rhythm.begins(ms(100), Haste::AtTheBeat);

        assert_eq!(rhythm.was_drawn(ms(103)), Some(ms(3)));
        assert_eq!(rhythm.was_drawn(ms(104)), None);
    }

    fn drawn_and_shown(rhythm: &mut Rhythm, late: u64, cost: Option<u64>) -> Duration {
        let starts = rhythm.starts(ms(111)).unwrap();
        let beat = rhythm.next_beat(starts);

        rhythm.begins(starts, Haste::AtTheBeat);

        if let Some(cost) = cost {
            rhythm.was_drawn(starts + ms(cost));
        }

        rhythm.was_shown(beat + ms(late));
        rhythm.has_changed();

        let next = rhythm.starts(beat + ms(late + 1)).unwrap();

        rhythm.next_beat(next) - next
    }

    fn blanked() -> Rhythm {
        lit(Rhythm::new(Refresh::Fixed { period: ms(10) }, ms(1)))
    }

    #[test]
    fn only_a_frame_that_was_drawn_in_time_and_shown_late_widens_the_margin() {
        const AT_FIRST: Duration = Duration::from_micros(1500);
        const WIDENED: Duration = Duration::from_micros(2000);

        for (late, cost, lead) in [
            (0, Some(0), AT_FIRST),
            (10, Some(0), WIDENED),
            (10, None, AT_FIRST),
        ] {
            let mut rhythm = blanked();

            rhythm.has_changed();

            assert_eq!(drawn_and_shown(&mut rhythm, late, cost), lead);
        }
    }

    #[test]
    fn neither_a_frame_that_could_wait_nor_one_in_haste_widens_the_margin() {
        let mut could_wait = blanked();

        could_wait.has_changed_a_little();

        assert_eq!(
            drawn_and_shown(&mut could_wait, 10, Some(0)),
            Duration::from_micros(1500)
        );

        let mut hurried = blanked();

        hurried.hurries(Haste::AtOnce);
        hurried.has_changed();
        hurried.starts(ms(111));
        hurried.begins(ms(111), Haste::AtOnce);
        hurried.was_drawn(ms(111));
        hurried.was_shown(ms(150));
        hurried.hurries(Haste::AtTheBeat);
        hurried.has_changed();

        let next = hurried.starts(ms(151)).unwrap();

        assert_eq!(hurried.next_beat(next) - next, Duration::from_micros(1500));
    }

    fn frame(rhythm: &mut Rhythm, changed: u64, drawing: Option<u64>) -> Duration {
        rhythm.has_changed();

        let starts = rhythm.starts(ms(changed)).unwrap();
        let beat = rhythm.next_beat(starts);

        let lead = beat - starts;

        rhythm.begins(starts, Haste::AtTheBeat);

        match drawing {
            Some(cost) => {
                rhythm.draws();
                rhythm.was_drawn(starts + ms(cost));
            }

            None => rhythm.was_passed(starts),
        }

        rhythm.was_shown(beat);
        lead
    }

    const DRAWN_LEAD: Duration = Duration::from_micros(7500);
    const PASSED_LEAD: Duration = Duration::from_micros(1500);

    #[test]
    fn a_picture_shown_as_it_is_begins_late_however_slow_the_drawn_frames_before_it_were() {
        let mut rhythm = blanked();

        frame(&mut rhythm, 111, Some(6));
        frame(&mut rhythm, 131, None);

        assert_eq!(frame(&mut rhythm, 151, None), PASSED_LEAD);
    }

    #[test]
    fn a_screen_known_to_need_drawing_again_is_planned_with_what_drawing_costs() {
        let mut rhythm = blanked();

        frame(&mut rhythm, 111, Some(6));
        frame(&mut rhythm, 131, None);
        rhythm.has_changed();

        let passed = rhythm.starts(ms(151)).unwrap();

        rhythm.draws();

        let drawn = rhythm.starts(ms(151)).unwrap();

        assert_eq!(rhythm.next_beat(drawn) - drawn, DRAWN_LEAD);
        assert!(drawn < passed, "{drawn:?} {passed:?}");
    }

    #[test]
    fn the_one_late_beat_of_a_change_to_drawing_widens_no_margin() {
        let mut rhythm = blanked();

        frame(&mut rhythm, 111, Some(6));
        frame(&mut rhythm, 131, None);
        rhythm.has_changed();

        let starts = rhythm.starts(ms(151)).unwrap();
        let beat = rhythm.next_beat(starts);

        rhythm.begins(starts, Haste::AtTheBeat);
        rhythm.draws();
        rhythm.was_drawn(starts + ms(6));
        rhythm.was_shown(beat + ms(10));

        assert_eq!(frame(&mut rhythm, 181, Some(6)), DRAWN_LEAD);
    }

    #[test]
    fn a_frame_without_drawing_that_was_ready_in_time_and_shown_late_widens_the_margin() {
        let mut rhythm = blanked();

        rhythm.has_changed();

        let starts = rhythm.starts(ms(111)).unwrap();
        let beat = rhythm.next_beat(starts);

        rhythm.begins(starts, Haste::AtTheBeat);
        rhythm.was_passed(starts);
        rhythm.was_shown(beat + ms(10));

        assert_eq!(
            frame(&mut rhythm, 141, None),
            PASSED_LEAD + Duration::from_micros(500)
        );
    }
}
