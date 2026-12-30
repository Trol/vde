use std::{
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};

use crate::{
    error::{Error, Result},
    notice::Notice,
};

const MOST: usize = 50;
const MOST_MISSED: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Expired = 1,
    Dismissed = 2,
    Withdrawn = 3,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Closed { id: u32, why: Why },
    Chosen { id: u32, action: String },
    Missed { count: usize },
}

type Tells = Box<dyn Fn() + Send>;

struct Shown {
    notice: Notice,
    ends: Option<Instant>,
}

struct Pinned {
    notices: Vec<Shown>,
    missed: Vec<Notice>,
    last: u32,
    is_lost: bool,
    tells: Option<Tells>,
}

pub struct Board {
    pinned: Mutex<Pinned>,
    is_changed: Condvar,
    clock: Condvar,
    says: Sender<Said>,
}

pub fn ends_at(now: Instant, lasts: Option<Duration>) -> Option<Instant> {
    lasts.and_then(|lasts| now.checked_add(lasts))
}

fn due(
    entries: impl IntoIterator<Item = (u32, Option<Instant>)>,
    at: Instant,
) -> (Vec<u32>, Option<Instant>) {
    let mut expired = Vec::new();
    let mut next: Option<Instant> = None;

    for (id, ends) in entries {
        let Some(ends) = ends else {
            continue;
        };

        if ends <= at {
            expired.push(id);
        } else {
            next = Some(next.map_or(ends, |earliest| earliest.min(ends)));
        }
    }

    (expired, next)
}

impl Pinned {
    fn numbered(&mut self, notice: Notice, replaces: u32) -> Notice {
        let id = if replaces == 0 {
            let mut candidate = self.last.checked_add(1).unwrap_or(1);

            while self.is_in_use(candidate) {
                candidate = candidate.checked_add(1).unwrap_or(1);
            }

            self.last = candidate;
            candidate
        } else {
            self.last = self.last.max(replaces);
            replaces
        };

        Notice { id, ..notice }
    }

    fn is_in_use(&self, id: u32) -> bool {
        self.notices.iter().any(|shown| shown.notice.id == id)
            || self.missed.iter().any(|known| known.id == id)
    }

    fn earliest_end(&self) -> Option<Instant> {
        self.notices.iter().filter_map(|shown| shown.ends).min()
    }
}

impl Board {
    pub fn new(says: Sender<Said>) -> Self {
        Self {
            pinned: Mutex::new(Pinned {
                notices: Vec::new(),
                missed: Vec::new(),
                last: 0,
                is_lost: false,
                tells: None,
            }),
            is_changed: Condvar::new(),
            clock: Condvar::new(),
            says,
        }
    }

    pub fn pin(&self, notice: Notice, replaces: u32, ends: Option<Instant>) -> u32 {
        let mut pinned = self.pinned.lock();

        let earliest = pinned.earliest_end();
        let notice = pinned.numbered(notice, replaces);
        let id = notice.id;
        let was_missed = pinned.missed.len();
        let shown = Shown { notice, ends };

        pinned.missed.retain(|known| known.id != id);

        match pinned
            .notices
            .iter_mut()
            .find(|known| known.notice.id == id)
        {
            Some(known) => *known = shown,
            None => pinned.notices.push(shown),
        }

        let over = pinned.notices.len().saturating_sub(MOST);
        let gone: Vec<Notice> = pinned
            .notices
            .drain(..over)
            .map(|shown| shown.notice)
            .collect();

        self.set_aside(&mut pinned, gone);

        if over == 0 && pinned.missed.len() != was_missed {
            self.count(&pinned);
        }

        if let Some(ends) = ends
            && earliest.is_none_or(|earliest| ends < earliest)
        {
            self.clock.notify_one();
        }

        self.tell(&pinned);
        id
    }

    pub fn miss(&self, notice: Notice, replaces: u32) -> u32 {
        let mut pinned = self.pinned.lock();

        let notice = pinned.numbered(notice, replaces);
        let id = notice.id;

        pinned.notices.retain(|known| known.notice.id != id);
        self.set_aside(&mut pinned, vec![notice]);
        self.tell(&pinned);
        id
    }

    pub fn close(&self, ids: &[u32], why: Why) {
        let mut pinned = self.pinned.lock();

        let was_missed = pinned.missed.len();
        let Pinned {
            notices, missed, ..
        } = &mut *pinned;

        let gone: Vec<u32> = notices
            .extract_if(.., |shown| ids.contains(&shown.notice.id))
            .map(|shown| shown.notice.id)
            .chain(
                missed
                    .extract_if(.., |notice| ids.contains(&notice.id))
                    .map(|notice| notice.id),
            )
            .collect();

        if gone.is_empty() {
            return;
        }

        for id in gone {
            self.say(Said::Closed { id, why });
        }

        if pinned.missed.len() != was_missed {
            self.count(&pinned);
        }

        self.tell(&pinned);
    }

    #[cfg(test)]
    fn expire_at(&self, at: Instant) -> Option<Instant> {
        let mut pinned = self.pinned.lock();

        self.expire_due(&mut pinned, at)
    }

    fn expire_due(&self, pinned: &mut Pinned, at: Instant) -> Option<Instant> {
        let (expired, next) = due(
            pinned
                .notices
                .iter()
                .map(|shown| (shown.notice.id, shown.ends)),
            at,
        );

        if !expired.is_empty() {
            let gone: Vec<Notice> = pinned
                .notices
                .extract_if(.., |shown| expired.contains(&shown.notice.id))
                .map(|shown| shown.notice)
                .collect();

            self.set_aside(pinned, gone);
            self.tell(pinned);
        }

        next
    }

    pub fn keep_time(&self) {
        let mut pinned = self.pinned.lock();

        loop {
            if pinned.is_lost {
                return;
            }

            let next = self.expire_due(&mut pinned, Instant::now());

            match next {
                Some(until) => {
                    self.clock.wait_until(&mut pinned, until);
                }

                None => {
                    self.clock.wait(&mut pinned);
                }
            }
        }
    }

    pub fn choose(&self, id: u32, action: &str) {
        let stays = self
            .notices()
            .iter()
            .chain(&self.missed())
            .find(|notice| notice.id == id)
            .is_none_or(|notice| notice.stays_after_an_action);

        self.say(Said::Chosen {
            id,
            action: action.to_owned(),
        });

        if !stays {
            self.close(&[id], Why::Dismissed);
        }
    }

    pub fn notices(&self) -> Vec<Notice> {
        self.pinned
            .lock()
            .notices
            .iter()
            .map(|shown| shown.notice.clone())
            .collect()
    }

    pub fn missed(&self) -> Vec<Notice> {
        self.pinned.lock().missed.clone()
    }

    pub fn how_many_were_missed(&self) -> usize {
        self.pinned.lock().missed.len()
    }

    pub fn tells(&self, tells: impl Fn() + Send + 'static) {
        self.pinned.lock().tells = Some(Box::new(tells));
    }

    pub fn is_lost(&self) {
        self.pinned.lock().is_lost = true;
        self.is_changed.notify_all();
        self.clock.notify_all();
    }

    pub fn wait_for_a_notice(&self) -> Result<()> {
        let mut pinned = self.pinned.lock();

        pinned.tells = None;

        while pinned.notices.is_empty() && !pinned.is_lost {
            self.is_changed.wait(&mut pinned);
        }

        if pinned.is_lost {
            Err(Error::CompositorGone)
        } else {
            Ok(())
        }
    }

    fn set_aside(&self, pinned: &mut Pinned, gone: Vec<Notice>) {
        if gone.is_empty() {
            return;
        }

        let (passing, kept): (Vec<Notice>, Vec<Notice>) =
            gone.into_iter().partition(|notice| notice.is_passing);

        pinned.missed.extend(kept);

        let over = pinned.missed.len().saturating_sub(MOST_MISSED);

        for gone in passing.into_iter().chain(pinned.missed.drain(..over)) {
            self.say(Said::Closed {
                id: gone.id,
                why: Why::Expired,
            });
        }

        self.count(pinned);
    }

    fn count(&self, pinned: &Pinned) {
        self.say(Said::Missed {
            count: pinned.missed.len(),
        });
    }

    fn say(&self, said: Said) {
        let _ = self.says.send(said);
    }

    fn tell(&self, pinned: &Pinned) {
        if let Some(tells) = &pinned.tells {
            tells();
        }

        self.is_changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            mpsc::{Receiver, channel},
        },
        thread,
        time::{Duration, Instant},
    };

    use super::{Board, MOST, Said, Why, due, ends_at};
    use crate::{error::Error, notice::Notice};

    fn board() -> (Board, Receiver<Said>) {
        let (says, said) = channel();

        (Board::new(says), said)
    }

    fn closed(id: u32) -> Said {
        Said::Closed {
            id,
            why: Why::Expired,
        }
    }

    fn notice(summary: &str) -> Notice {
        Notice::new("Program", summary, "", &[])
    }

    #[test]
    fn a_notice_that_replaces_another_keeps_its_place_and_outlives_its_time() {
        let (board, said) = board();
        let now = Instant::now();
        let soon = now + Duration::from_secs(1);

        let first = board.pin(notice("First"), 0, Some(soon));
        let second = board.pin(notice("Second"), 0, None);

        assert_eq!(board.pin(notice("First again"), first, None), first);
        assert_eq!(board.expire_at(soon + Duration::from_secs(1)), None);

        let shown: Vec<(u32, String)> = board
            .notices()
            .into_iter()
            .map(|notice| (notice.id, notice.summary))
            .collect();

        assert_eq!(
            shown,
            [
                (first, "First again".to_owned()),
                (second, "Second".to_owned())
            ]
        );
        assert!(said.try_recv().is_err());
    }

    #[test]
    fn a_program_is_told_once_why_its_notice_went() {
        let (board, said) = board();
        let soon = Instant::now() + Duration::from_secs(1);

        let id = board.pin(notice("First"), 0, Some(soon));

        board.close(&[id], Why::Withdrawn);
        board.close(&[id], Why::Dismissed);
        board.expire_at(soon + Duration::from_secs(1));

        assert_eq!(
            said.try_iter().collect::<Vec<_>>(),
            [Said::Closed {
                id,
                why: Why::Withdrawn
            }]
        );
    }

    #[test]
    fn an_action_ends_a_notice_unless_it_stays() {
        let (board, said) = board();
        let first = board.pin(notice("First"), 0, None);
        let second = board.pin(
            Notice {
                stays_after_an_action: true,
                ..notice("Second")
            },
            0,
            None,
        );

        board.choose(first, "reply");
        board.choose(second, "next");

        assert_eq!(board.notices().len(), 1);
        assert_eq!(said.try_iter().count(), 3);
    }

    #[test]
    fn a_program_that_never_stops_pushes_out_the_oldest() {
        let (board, said) = board();

        for _ in 0..MOST + 3 {
            board.pin(notice("Again"), 0, None);
        }

        assert_eq!(board.notices().len(), MOST);
        assert_eq!(board.notices()[0].id, 4);
        assert_eq!(said.try_iter().last(), Some(Said::Missed { count: 3 }));
    }

    #[test]
    fn what_was_not_seen_is_kept_until_it_is_looked_through() {
        let (board, said) = board();
        let soon = Instant::now() + Duration::from_secs(1);

        let first = board.pin(notice("First"), 0, Some(soon));
        let second = board.miss(notice("Second"), 0);
        let passing = Notice {
            is_passing: true,
            ..notice("Passing")
        };
        let passing = board.pin(passing, 0, Some(soon));

        board.expire_at(soon);

        let missed: Vec<u32> = board.missed().iter().map(|notice| notice.id).collect();

        assert_eq!(missed, [second, first]);
        assert!(board.notices().is_empty());
        assert!(said.try_iter().all(|said| said != closed(first)));

        board.pin(notice("Second again"), second, None);

        assert_eq!(board.how_many_were_missed(), 1);

        board.close(&[first, second], Why::Dismissed);

        assert!(board.missed().is_empty() && board.notices().is_empty());
        assert!(said.try_iter().any(|said| {
            said == Said::Closed {
                id: first,
                why: Why::Dismissed,
            }
        }));
        assert_ne!(passing, 0);
    }

    #[test]
    fn waiting_ends_with_a_notice_or_with_the_compositor() {
        let (board, _said) = board();

        board.pin(notice("First"), 0, None);

        assert!(board.wait_for_a_notice().is_ok());

        board.is_lost();

        assert!(matches!(
            board.wait_for_a_notice(),
            Err(Error::CompositorGone)
        ));
    }

    #[test]
    fn a_number_a_program_named_is_not_given_out_again() {
        let (board, _said) = board();

        let named = board.pin(notice("Named"), 1, None);
        let next = board.pin(notice("Next"), 0, None);

        assert_eq!(named, 1);
        assert_ne!(next, 1);
        assert_ne!(next, 0);

        let high = board.pin(notice("High"), 10, None);
        let after_high = board.pin(notice("After"), 0, None);

        assert_eq!(high, 10);
        assert!(after_high > 10);

        let last = board.miss(notice("Last"), u32::MAX);
        let wrapped = board.pin(notice("Wrapped"), 0, None);

        assert_eq!(last, u32::MAX);
        assert_ne!(wrapped, 0);
        assert_ne!(wrapped, named);
        assert_ne!(wrapped, next);
    }

    #[test]
    fn what_is_due_and_when_to_wake_next_are_found_without_waiting() {
        let now = Instant::now();
        let past = now;
        let later = now + Duration::from_secs(5);
        let latest = now + Duration::from_secs(20);

        assert_eq!(due([(1, None), (2, None)], now), (vec![], None));
        assert_eq!(
            due(
                [
                    (1, Some(past)),
                    (2, Some(latest)),
                    (3, Some(later)),
                    (4, None)
                ],
                now
            ),
            (vec![1], Some(later))
        );
        assert_eq!(
            due([(2, Some(latest)), (3, Some(later))], later),
            (vec![3], Some(latest))
        );
        assert_eq!(ends_at(now, Some(Duration::MAX)), None);
        assert_eq!(ends_at(now, None), None);
    }

    #[test]
    fn one_clock_expires_many_notices_and_wakes_for_an_earlier_one() {
        let (says, _said) = channel();
        let board = Arc::new(Board::new(says));
        let clock = Arc::clone(&board);
        let keeper = thread::spawn(move || clock.keep_time());

        let now = Instant::now();
        let slow = board.pin(notice("Slow"), 0, Some(now + Duration::from_secs(60)));
        let fast = board.pin(notice("Fast"), 0, Some(now + Duration::from_millis(15)));

        for index in 0..30 {
            let offset = Duration::from_millis(10 + index);

            board.pin(notice("Many"), 0, Some(now + offset));
        }

        let until = Instant::now() + Duration::from_secs(5);

        while board.notices().len() > 1 {
            assert!(Instant::now() < until);

            thread::sleep(Duration::from_millis(5));
        }

        let left: Vec<u32> = board.notices().iter().map(|notice| notice.id).collect();

        assert_eq!(left, [slow]);
        assert_ne!(fast, slow);

        board.is_lost();
        keeper.join().unwrap();
    }
}
