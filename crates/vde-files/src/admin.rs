use std::{path::PathBuf, sync::Arc};

use vde_toolkit::{
    Desk,
    widgets::{Question, TabId},
};
use vde_words::common;
use vde_work::{Answer, Helper, Work, name_of};

use crate::{
    behind::{Line, next_number},
    doing::{Cut, Deed},
    files::{Files, Message},
    words,
};

#[derive(Clone, Debug)]
pub enum Asking {
    Begin(Option<Box<Pending>>),
    Stop,
    Said(u64, Box<Answer>),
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
    pub line: Option<Line>,
}

impl Admin {
    pub fn helper(&self) -> Option<&Helper> {
        self.helper.as_ref().filter(|_| self.is_ready)
    }

    pub fn given_away(&mut self) -> Option<(Helper, u64)> {
        self.is_ready = false;
        self.helper.take().map(|helper| (helper, self.number))
    }

    pub fn is_given(&mut self, (helper, number): (Helper, u64)) {
        self.helper = Some(helper);
        self.number = number;
        self.is_ready = true;
    }

    fn ends(&mut self) {
        *self = Self {
            number: next_number(),
            ..Self::default()
        };
    }
}

impl Pending {
    fn asked(&self) -> String {
        match self {
            Self::Look(_, path) => words::admin_look_into(name_of(path)),
            Self::Do(..) => words::admin_do_that().to_owned(),
        }
    }
}

impl Files {
    pub fn offer_an_administrator(&self, pending: Pending, desk: &mut Desk<Message>) {
        desk.ask(
            Question::new(
                pending.asked(),
                words::admin_offer_body().to_owned(),
                words::admin_begin(),
                Message::Admin(Asking::Begin(Some(Box::new(pending)))),
            )
            .or(common::not_now()),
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

            Asking::Said(_, answer) => self.hear_the_helper(*answer, desk),
        }
    }

    fn hear_the_helper(&mut self, answer: Answer, desk: &mut Desk<Message>) {
        match answer {
            Answer::IsReady => {
                self.admin.is_ready = true;
                self.go_on_with_what_waited(desk);
            }

            Answer::Read(number, read) => {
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

            Answer::GoesOn(number, told) => self.does(Deed::GoesOn(number, told), desk),

            Answer::IsDone(number, outcome) => {
                self.does(Deed::IsDone(number, Arc::new(outcome)), desk);
            }

            Answer::IsGone => {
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

        self.admin.number = next_number();

        let number = self.admin.number;
        let line = Line::to(post);

        self.admin.line = Some(line.clone());

        match Helper::started(move |answer| {
            line.send(Message::Admin(Asking::Said(number, Box::new(answer))))
        }) {
            Ok(helper) => self.admin.helper = Some(helper),
            Err(error) => desk.say(error.told()),
        }
    }

    fn go_on_with_what_waited(&mut self, desk: &mut Desk<Message>) {
        match self.admin.pending.take() {
            None => {}
            Some(Pending::Do(work, cut)) => self.start_now_for(work, cut, desk),

            Some(Pending::Look(tab, path)) => {
                self.own.step_back();
                self.turn_to(tab);
                self.go(path, desk);
            }
        }
    }

    fn lose_what_the_helper_did(&mut self, desk: &mut Desk<Message>) {
        if self.doing.lose_what_the_helper_did() {
            desk.say(words::admin_cut_off());
        }
    }
}
