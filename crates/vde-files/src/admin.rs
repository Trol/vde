use std::{path::PathBuf, sync::Arc};

use vde_toolkit::{
    Desk,
    widgets::{Question, TabId},
};
use vde_work::{Answer, Helper, Work, name_of};

use crate::{
    doing::{Cut, Deed},
    files::{Files, Message},
};

#[derive(Clone, Debug)]
pub enum Asking {
    Begin(Option<Box<Pending>>),
    Stop,
    Said(u64, Answer),
}

#[derive(Clone, Debug)]
pub enum Pending {
    Look(TabId, PathBuf),
    Do(Work, Option<Cut>),
}

#[derive(Debug, Default)]
pub struct Admin {
    helper: Option<Helper>,
    is_ready: bool,
    pending: Option<Pending>,
    number: u64,
}

impl Admin {
    pub fn helper(&self) -> Option<&Helper> {
        self.helper.as_ref().filter(|_| self.is_ready)
    }

    fn ends(&mut self) {
        *self = Self {
            number: self.number + 1,
            ..Self::default()
        };
    }
}

impl Pending {
    fn asked(&self) -> String {
        match self {
            Self::Look(_, path) => {
                format!("Only the administrator may look into {}", name_of(path))
            }

            Self::Do(..) => "Only the administrator may do that".to_owned(),
        }
    }
}

impl Files {
    pub fn offer_an_administrator(&self, pending: Pending, desk: &mut Desk<Message>) {
        desk.ask(
            Question::new(
                pending.asked(),
                "Everything done in this window is done as the administrator until you stop it."
                    .to_owned(),
                "Be the administrator",
                Message::Admin(Asking::Begin(Some(Box::new(pending)))),
            )
            .or("Not now"),
        );
    }

    pub fn administer(&mut self, asking: Asking, desk: &mut Desk<Message>) {
        match asking {
            Asking::Begin(pending) => self.begin_as_the_administrator(pending, desk),

            Asking::Said(number, _) if number != self.admin.number => {}

            Asking::Stop => {
                self.admin.ends();
                self.lose_what_the_helper_did(desk);
            }

            Asking::Said(_, Answer::IsReady) => {
                self.admin.is_ready = true;
                self.go_on_with_what_waited(desk);
            }

            Asking::Said(_, Answer::Read(number, read)) => {
                let tab = self
                    .seen
                    .iter()
                    .find(|(_, seen)| {
                        seen.asked
                            .as_ref()
                            .is_some_and(|asked| asked.number == number)
                    })
                    .map(|(tab, _)| *tab);

                match (tab, read) {
                    (Some(tab), Ok(folder)) => {
                        self.take(tab, number, Arc::new(Ok(folder)), None, desk);
                    }

                    (Some(tab), Err(trouble)) => {
                        if let Some(seen) = self.seen.get_mut(&tab) {
                            seen.asked = None;
                        }

                        desk.say(trouble.told);
                    }

                    (None, _) => {}
                }
            }

            Asking::Said(_, Answer::GoesOn(number, told)) => {
                self.does(Deed::GoesOn(number, told), desk);
            }

            Asking::Said(_, Answer::IsDone(number, outcome)) => {
                self.does(Deed::IsDone(number, Arc::new(outcome)), desk);
            }

            Asking::Said(_, Answer::IsGone) => {
                self.admin.ends();
                self.lose_what_the_helper_did(desk);
            }
        }
    }

    fn begin_as_the_administrator(
        &mut self,
        pending: Option<Box<Pending>>,
        desk: &mut Desk<Message>,
    ) {
        let post = desk.post();

        self.admin.pending = pending.map(|pending| *pending);

        if self.admin.helper().is_some() {
            self.go_on_with_what_waited(desk);
            return;
        }

        self.admin.number += 1;

        let number = self.admin.number;

        match Helper::started(move |answer| post.send(Message::Admin(Asking::Said(number, answer))))
        {
            Ok(helper) => self.admin.helper = Some(helper),
            Err(error) => desk.say(error.told()),
        }
    }

    fn go_on_with_what_waited(&mut self, desk: &mut Desk<Message>) {
        match self.admin.pending.take() {
            None => {}
            Some(Pending::Do(work, cut)) => self.start_now_for(work, cut, desk),

            Some(Pending::Look(tab, path)) => {
                self.tabs.focus(tab);
                self.go(path, desk);
            }
        }
    }

    fn lose_what_the_helper_did(&mut self, desk: &mut Desk<Message>) {
        if self.doing.lose_what_the_helper_did() {
            desk.say("The administrator's work was cut off");
        }
    }
}
