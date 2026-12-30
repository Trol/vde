use std::sync::mpsc::Sender;

use parking_lot::{Condvar, Mutex};

use crate::{
    error::{Error, Result},
    notice::Notice,
};

const MOST: usize = 50;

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
}

type Tells = Box<dyn Fn() + Send>;

struct Pinned {
    notices: Vec<Notice>,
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

impl Board {
    pub fn new(says: Sender<Said>) -> Self {
        Self {
            pinned: Mutex::new(Pinned {
                notices: Vec::new(),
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

        pinned.editions += 1;

        let edition = pinned.editions;
        let id = if replaces == 0 {
            pinned.last = pinned.last.checked_add(1).unwrap_or(1);
            pinned.last
        } else {
            replaces
        };
        let notice = Notice {
            id,
            edition,
            ..notice
        };

        match pinned.notices.iter_mut().find(|known| known.id == id) {
            Some(known) => *known = notice,
            None => pinned.notices.push(notice),
        }

        let over = pinned.notices.len().saturating_sub(MOST);

        for gone in pinned.notices.drain(..over) {
            self.say(Said::Closed {
                id: gone.id,
                why: Why::Expired,
            });
        }

        self.tell(&pinned);
        (id, edition)
    }

    pub fn close(&self, id: u32, why: Why) {
        self.take_off(why, |notice| notice.id == id);
    }

    pub fn expire(&self, id: u32, edition: u64) {
        self.take_off(Why::Expired, |notice| {
            notice.id == id && notice.edition == edition
        });
    }

    pub fn choose(&self, id: u32, action: &str) {
        let stays = self
            .notices()
            .iter()
            .find(|notice| notice.id == id)
            .is_none_or(|notice| notice.stays_after_an_action);

        self.say(Said::Chosen {
            id,
            action: action.to_owned(),
        });

        if !stays {
            self.close(id, Why::Dismissed);
        }
    }

    pub fn notices(&self) -> Vec<Notice> {
        self.pinned.lock().notices.clone()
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

    fn take_off(&self, why: Why, is_meant: impl Fn(&Notice) -> bool) {
        let mut pinned = self.pinned.lock();
        let Some(at) = pinned.notices.iter().position(is_meant) else {
            return;
        };
        let id = pinned.notices.remove(at).id;

        self.say(Said::Closed { id, why });
        self.tell(&pinned);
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

        board.close(id, Why::Withdrawn);
        board.close(id, Why::Dismissed);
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
        assert_eq!(said.try_iter().count(), 3);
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
