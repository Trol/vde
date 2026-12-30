use std::sync::mpsc::Sender;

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

struct Pinned {
    notices: Vec<Notice>,
    missed: Vec<Notice>,
    last: u32,
    editions: u64,
    is_lost: bool,
    tells: Option<Tells>,
}

pub struct Board {
    pinned: Mutex<Pinned>,
    is_changed: Condvar,
    says: Sender<Said>,
}

impl Pinned {
    fn numbered(&mut self, notice: Notice, replaces: u32) -> Notice {
        self.editions += 1;

        let id = if replaces == 0 {
            self.last = self.last.checked_add(1).unwrap_or(1);
            self.last
        } else {
            replaces
        };

        Notice {
            id,
            edition: self.editions,
            ..notice
        }
    }
}

impl Board {
    pub fn new(says: Sender<Said>) -> Self {
        Self {
            pinned: Mutex::new(Pinned {
                notices: Vec::new(),
                missed: Vec::new(),
                last: 0,
                editions: 0,
                is_lost: false,
                tells: None,
            }),
            is_changed: Condvar::new(),
            says,
        }
    }

    pub fn pin(&self, notice: Notice, replaces: u32) -> (u32, u64) {
        let mut pinned = self.pinned.lock();

        let notice = pinned.numbered(notice, replaces);
        let (id, edition) = (notice.id, notice.edition);
        let was_missed = pinned.missed.len();

        pinned.missed.retain(|known| known.id != id);

        match pinned.notices.iter_mut().find(|known| known.id == id) {
            Some(known) => *known = notice,
            None => pinned.notices.push(notice),
        }

        let over = pinned.notices.len().saturating_sub(MOST);
        let gone: Vec<Notice> = pinned.notices.drain(..over).collect();

        self.set_aside(&mut pinned, gone);

        if over == 0 && pinned.missed.len() != was_missed {
            self.count(&pinned);
        }

        self.tell(&pinned);
        (id, edition)
    }

    pub fn miss(&self, notice: Notice, replaces: u32) -> u32 {
        let mut pinned = self.pinned.lock();

        let notice = pinned.numbered(notice, replaces);
        let id = notice.id;

        pinned.notices.retain(|known| known.id != id);
        self.set_aside(&mut pinned, vec![notice]);
        self.tell(&pinned);
        id
    }

    pub fn close(&self, ids: &[u32], why: Why) {
        let mut pinned = self.pinned.lock();

        let was_missed = pinned.missed.len();
        let is_meant = |notice: &mut Notice| ids.contains(&notice.id);
        let Pinned {
            notices, missed, ..
        } = &mut *pinned;

        let gone: Vec<u32> = notices
            .extract_if(.., is_meant)
            .chain(missed.extract_if(.., is_meant))
            .map(|notice| notice.id)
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

    pub fn expire(&self, id: u32, edition: u64) {
        let mut pinned = self.pinned.lock();

        let gone: Vec<Notice> = pinned
            .notices
            .extract_if(.., |notice| notice.id == id && notice.edition == edition)
            .collect();

        if !gone.is_empty() {
            self.set_aside(&mut pinned, gone);
            self.tell(&pinned);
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
        self.pinned.lock().notices.clone()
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
    use std::sync::mpsc::{Receiver, channel};

    use super::{Board, MOST, Said, Why};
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

        let (first, edition) = board.pin(notice("First"), 0);
        let (second, _) = board.pin(notice("Second"), 0);

        assert_eq!(board.pin(notice("First again"), first).0, first);

        board.expire(first, edition);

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
        let (id, edition) = board.pin(notice("First"), 0);

        board.close(&[id], Why::Withdrawn);
        board.close(&[id], Why::Dismissed);
        board.expire(id, edition);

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
        let (first, _) = board.pin(notice("First"), 0);
        let (second, _) = board.pin(
            Notice {
                stays_after_an_action: true,
                ..notice("Second")
            },
            0,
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
            board.pin(notice("Again"), 0);
        }

        assert_eq!(board.notices().len(), MOST);
        assert_eq!(board.notices()[0].id, 4);
        assert_eq!(said.try_iter().last(), Some(Said::Missed { count: 3 }));
    }

    #[test]
    fn what_was_not_seen_is_kept_until_it_is_looked_through() {
        let (board, said) = board();
        let (first, edition) = board.pin(notice("First"), 0);
        let second = board.miss(notice("Second"), 0);
        let passing = Notice {
            is_passing: true,
            ..notice("Passing")
        };

        let (passing, of_passing) = board.pin(passing, 0);

        board.expire(first, edition);
        board.expire(passing, of_passing);

        let missed: Vec<u32> = board.missed().iter().map(|notice| notice.id).collect();

        assert_eq!(missed, [second, first]);
        assert!(board.notices().is_empty());
        assert!(said.try_iter().all(|said| said != closed(first)));

        board.pin(notice("Second again"), second);

        assert_eq!(board.how_many_were_missed(), 1);

        board.close(&[first, second], Why::Dismissed);

        assert!(board.missed().is_empty() && board.notices().is_empty());
        assert!(said.try_iter().any(|said| {
            said == Said::Closed {
                id: first,
                why: Why::Dismissed,
            }
        }));
    }

    #[test]
    fn waiting_ends_with_a_notice_or_with_the_compositor() {
        let (board, _said) = board();

        board.pin(notice("First"), 0);

        assert!(board.wait_for_a_notice().is_ok());

        board.is_lost();

        assert!(matches!(
            board.wait_for_a_notice(),
            Err(Error::CompositorGone)
        ));
    }
}
