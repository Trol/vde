mod deeds;
mod draw;
mod error;
mod history;
mod kept;
mod kind;
mod layout;
mod pinned;
mod signs;
mod words;

use std::{process::ExitCode, sync::Arc, thread, time::Duration};

use parking_lot::Mutex;
use vde_programs::Kind;
use vde_toolkit::{
    Ready,
    config::Settings,
    reached,
    wayland::{Choosing, Copied, Copies, Giver, Pasting, Summons},
};

use crate::{
    error::Result,
    history::History,
    kept::{Heard, Shelf},
    signs::{Finder, Signs},
};

pub trait Gives: Send {
    fn give(&self, copied: &Arc<Copied>);

    fn give_nothing(&self);

    fn paste(&self, pasting: Pasting);
}

#[derive(Default)]
pub struct Keeper {
    pub shelf: Mutex<Shelf>,
    pub signs: Mutex<Signs>,
    finder: Mutex<Finder>,
    giver: Mutex<Option<Box<dyn Gives>>>,
}

impl Gives for Giver {
    fn give(&self, copied: &Arc<Copied>) {
        Giver::give(self, copied);
    }

    fn give_nothing(&self) {
        Giver::give_nothing(self);
    }

    fn paste(&self, pasting: Pasting) {
        Giver::paste(self, pasting);
    }
}

impl Keeper {
    pub fn give(&self, copied: &Arc<Copied>) {
        if let Some(giver) = &*self.giver.lock() {
            giver.give(copied);
        }
    }

    pub fn paste(&self, pasting: Pasting) {
        if let Some(giver) = &*self.giver.lock() {
            giver.paste(pasting);
        }
    }

    pub fn give_nothing(&self) {
        if let Some(giver) = &*self.giver.lock() {
            giver.give_nothing();
        }
    }

    fn finds_the_signs(&self) {
        let kept = self.shelf.lock().all();
        let known = self.signs.lock().clone();

        let found = self.finder.lock().finds(&kept, &known);

        self.signs.lock().learn(found);
    }

    fn keeps(self: &Arc<Self>) -> Result<()> {
        let keeper = Arc::clone(self);
        let copies = Copies::heard(&reached()?, move |news, made_in| {
            let most = Settings::load().unwrap_or_default().clipboard.keeps;
            let heard = Heard::of(news, made_in);

            let again = keeper.shelf.lock().hears(heard, most as usize);

            if let Some(copied) = again {
                keeper.give(&copied);
            }

            keeper.finds_the_signs();
        })?;

        *self.giver.lock() = Some(Box::new(copies.giver()));

        let last = self.shelf.lock().last();

        if let Some(copied) = last {
            self.give(&copied);
        }

        self.finds_the_signs();

        Ok(copies.go_on()?)
    }
}

fn pasting_into(app_id: &str) -> Pasting {
    let programs = vde_programs::all();
    let is_a_terminal = vde_programs::of_a_window(&programs, app_id)
        .is_some_and(|program| program.kind == Kind::Terminal);

    if is_a_terminal {
        Pasting::AsInATerminal
    } else {
        Pasting::Usual
    }
}

fn main() -> ExitCode {
    vde_toolkit::config::speak();
    vde_core::outcome("vde-clipboard", done())
}

fn done() -> Result<()> {
    const UNTIL_ANOTHER_IS_THERE: Duration = Duration::from_millis(200);

    let keeper = Arc::<Keeper>::default();
    let keeps = Arc::clone(&keeper);

    thread::spawn(move || {
        loop {
            if let Err(error) = keeps.keeps() {
                eprintln!("vde-clipboard: what is copied is not kept for now: {error}");
            }

            thread::sleep(UNTIL_ANOTHER_IS_THERE);
        }
    });

    loop {
        match shown_when_asked(&keeper) {
            Err(error) if error.is_of_a_lost_connection() => {
                thread::sleep(UNTIL_ANOTHER_IS_THERE);
            }

            done => return done,
        }
    }
}

fn shown_when_asked(keeper: &Arc<Keeper>) -> Result<()> {
    let mut summons = Summons::awaited(Choosing::OfWhatWasCopied)?;
    let mut ready: Option<Ready> = None;

    loop {
        summons.wait()?;

        if ready.is_none() {
            ready = Some(Ready::new()?);
        }

        if let Some(ready) = &ready {
            let settings = ready.settings();

            ready.run(History::new(
                Arc::clone(keeper),
                settings
                    .clipboard
                    .pastes
                    .then(|| pasting_into(summons.over())),
                settings.clipboard.keeps as usize,
                summons.pointed(),
            ))?;
        }
    }
}
