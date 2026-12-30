mod error;
mod kept;
mod pinned;

use std::{process::ExitCode, sync::Arc, thread, time::Duration};

use parking_lot::Mutex;
use vde_programs::Kind;
use vde_toolkit::{
    App, Asking, Command, Desk, Element, Place, Ready,
    config::Settings,
    reached,
    wayland::{Choosing, Copied, Copies, Giver, Pasting, Summons},
    widgets::Icon,
};

use crate::{
    error::Result,
    kept::{Heard, Kept, Shelf, What},
};

const SHOWN_AT_MOST: usize = 3;

#[derive(Default)]
struct Keeper {
    shelf: Mutex<Shelf>,
    giver: Mutex<Option<Giver>>,
}

struct History {
    kept: Vec<Kept>,
    keeper: Arc<Keeper>,
    pastes: Option<Pasting>,
    hangs_at: (i32, i32),
}

#[derive(Clone, Debug)]
enum Message {
    Take(usize),
    TurnThePin(usize),
    TakeAway(usize),
    Clear,
}

impl Keeper {
    fn give(&self, copied: &Arc<Copied>) {
        if let Some(giver) = &*self.giver.lock() {
            giver.give(copied);
        }
    }

    fn paste(&self, pasting: Pasting) {
        if let Some(giver) = &*self.giver.lock() {
            giver.paste(pasting);
        }
    }

    fn give_nothing(&self) {
        if let Some(giver) = &*self.giver.lock() {
            giver.give_nothing();
        }
    }

    fn keeps(self: &Arc<Self>) -> Result<()> {
        let keeper = Arc::clone(self);
        let copies = Copies::heard(&reached()?, move |news| {
            let most = Settings::load().unwrap_or_default().clipboard.keeps;
            let heard = Heard::of(news);

            let again = keeper.shelf.lock().hears(heard, most as usize);

            if let Some(copied) = again {
                keeper.give(&copied);
            }
        })?;

        *self.giver.lock() = Some(copies.giver());

        let last = self.shelf.lock().last();

        if let Some(copied) = last {
            self.give(&copied);
        }

        Ok(copies.go_on()?)
    }
}

impl App for History {
    type Message = Message;

    fn title(&self) -> String {
        "What was copied".to_owned()
    }

    fn place(&self) -> Place {
        Place::Overlay
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        desk.show_the_commands();
    }

    fn view(&self) -> Element<Message> {
        Element::Spread
    }

    fn asks_for_a_command_by(&self) -> Option<Asking> {
        Some(Asking {
            unless_typed: "Search what you copied",
            nothing: if self.kept.is_empty() {
                "What you copy shows up here"
            } else {
                "Nothing found"
            },
            is_in_two_lines: true,
            hangs_at: Some(self.hangs_at),
        })
    }

    fn asks_to_sweep(&self) -> Option<(&'static str, Message)> {
        self.kept
            .iter()
            .any(|kept| !kept.is_pinned)
            .then_some(("Clear all", Message::Clear))
    }

    fn commands(&self) -> Vec<Command<Message>> {
        self.kept
            .iter()
            .enumerate()
            .map(|(place, kept)| {
                command_of(place, &kept.what)
                    .beside(Icon::Pin, kept.is_pinned, Message::TurnThePin(place))
                    .beside(Icon::Trash, false, Message::TakeAway(place))
            })
            .collect()
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        let done = match message {
            Message::Clear => {
                self.keeper.shelf.lock().clear();
                self.keeper.give_nothing();
                Ok(())
            }

            Message::Take(place) => {
                let copied = &self.kept[place].copied;

                self.keeper.shelf.lock().takes_out(copied);
                self.keeper.give(copied);

                if let Some(pasting) = self.pastes {
                    self.keeper.paste(pasting);
                }

                desk.close();
                Ok(())
            }

            Message::TurnThePin(place) => self
                .keeper
                .shelf
                .lock()
                .turn_the_pin(&self.kept[place].copied),

            Message::TakeAway(place) => {
                let done = self
                    .keeper
                    .shelf
                    .lock()
                    .takes_away(&self.kept[place].copied);

                if matches!(done, Ok(true)) {
                    self.keeper.give_nothing();
                }

                done.map(drop)
            }
        };

        if let Err(error) = done {
            eprintln!("vde-clipboard: what is pinned is not written down: {error}");
        }

        self.kept = self.keeper.shelf.lock().all();
        desk.renew_the_commands();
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

fn command_of(place: usize, what: &What) -> Command<Message> {
    let means = Message::Take(place);

    match what {
        What::Text { start, lines } => {
            let command = Command::new(Icon::Pencil, start, means);

            if *lines > SHOWN_AT_MOST {
                command.about(format!("{lines} lines"))
            } else {
                command
            }
        }

        What::Files {
            first,
            others,
            seen,
        } => Command::new(Icon::File, first, means)
            .about(match others {
                0 => "File".to_owned(),
                1 => "and 1 more file".to_owned(),
                _ => format!("and {others} more files"),
            })
            .pictured(seen.clone()),

        What::Picture { seen, size } => Command::new(Icon::Image, "Picture", means)
            .about(format!("{} × {}", size.width, size.height))
            .pictured(seen.clone()),

        What::Other { kind } => Command::new(Icon::File, kind, means),
    }
}

fn main() -> ExitCode {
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

        let kept = keeper.shelf.lock().all();

        if let Some(ready) = &ready {
            let is_pasted = ready.settings().clipboard.pastes;

            ready.run(History {
                kept,
                keeper: Arc::clone(keeper),
                pastes: is_pasted.then(|| pasting_into(summons.over())),
                hangs_at: summons.pointed(),
            })?;
        }
    }
}
