mod deeds;
mod draw;
mod error;
mod history;
mod kept;
mod kind;
mod layout;
mod picker;
mod pinned;
mod signs;
mod words;

use std::{process::ExitCode, sync::Arc, thread, time::Duration};

use parking_lot::Mutex;
use vde_emoji::Book;
use vde_programs::Kind;
use vde_toolkit::{
    Post, Ready,
    config::Settings,
    reached,
    wayland::{Choosing, Copied, Copies, Giver, Pasting, Summons},
};

use crate::{
    error::Result,
    history::{History, Message},
    kept::{Heard, Shelf},
    picker::{OpensAt, Picker, Remembered},
    signs::{Finder, Signs},
};

pub trait Gives: Send {
    fn give(&self, copied: &Arc<Copied>);

    fn give_nothing(&self);

    fn paste(&self, pasting: Pasting);

    fn insert(&self, text: &str, pasting: Pasting);
}

#[derive(Default)]
pub struct Keeper {
    pub shelf: Mutex<Shelf>,
    pub signs: Mutex<Signs>,
    finder: Mutex<Finder>,
    giver: Mutex<Option<Box<dyn Gives>>>,
    shown: Mutex<Option<Post<Message>>>,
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

    fn insert(&self, text: &str, pasting: Pasting) {
        Giver::insert(self, text, pasting);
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

    pub fn insert(&self, text: &str, pasting: Pasting) {
        if let Some(giver) = &*self.giver.lock() {
            giver.insert(text, pasting);
        }
    }

    pub fn give_nothing(&self) {
        if let Some(giver) = &*self.giver.lock() {
            giver.give_nothing();
        }
    }

    pub fn is_looked_at(&self, by: Post<Message>) {
        *self.shown.lock() = Some(by);
    }

    fn tells_who_looks(&self) {
        self.shown
            .lock()
            .take_if(|shown| !shown.send(Message::ThereIsMore));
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
            keeper.tells_who_looks();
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
    if let Some(made) = vde_picture::makes_pictures(&vde_toolkit::render::Pages) {
        return made;
    }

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
    let mut summons = Summons::awaited(&[Choosing::OfWhatWasCopied, Choosing::OfEmoji])?;
    let mut ready: Option<Ready> = None;
    let mut picks: Option<(Arc<Book>, Remembered)> = None;

    loop {
        let choosing = summons.wait()?;

        if ready.is_none() {
            ready = Some(Ready::new()?);
        }

        let Some(ready) = &ready else {
            continue;
        };
        let settings = ready.settings();
        let most = settings.clipboard.keeps as usize;

        if choosing == Choosing::OfEmoji {
            let language = vde_words::spoken();
            let (_, remembered) = picks
                .take_if(|(book, _)| book.language() != language)
                .unzip();

            let (book, remembered) = picks.get_or_insert_with(|| {
                (
                    Arc::new(Book::in_language(language)),
                    remembered.unwrap_or_else(Remembered::of_the_person),
                )
            });
            let over = summons.over();

            ready.run(Picker::new(
                Arc::clone(keeper),
                Arc::clone(book),
                remembered.clone(),
                (!over.is_empty()).then(|| pasting_into(over)),
                most,
                summons
                    .caret()
                    .map_or(OpensAt::Pointer(summons.pointed()), OpensAt::Caret),
            ))?;
        } else {
            ready.run(History::new(
                Arc::clone(keeper),
                settings
                    .clipboard
                    .pastes
                    .then(|| pasting_into(summons.over())),
                most,
                summons.pointed(),
            ))?;
        }
    }
}
