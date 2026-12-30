mod error;
mod kept;

use std::{process::ExitCode, sync::Arc, thread, time::Duration};

use parking_lot::Mutex;
use vde_toolkit::{
    App, Asking, Command, Desk, Element, Place, Ready,
    config::Settings,
    reached,
    wayland::{Choosing, Copied, Copies, Giver, Summons},
    widgets::Icon,
};

use crate::{
    error::Result,
    kept::{Kept, Shelf, What},
};

#[derive(Default)]
struct Keeper {
    shelf: Mutex<Shelf>,
    giver: Mutex<Option<Giver>>,
}

struct History {
    kept: Vec<Kept>,
    keeper: Arc<Keeper>,
}

#[derive(Clone, Debug)]
enum Message {
    Take(usize),
    Forget,
}

impl Keeper {
    fn give(&self, copied: &Arc<Copied>) {
        if let Some(giver) = &*self.giver.lock() {
            giver.give(copied);
        }
    }

    fn keeps(self: &Arc<Self>) -> Result<()> {
        let keeper = Arc::clone(self);
        let copies = Copies::heard(&reached()?, move |news| {
            let most = Settings::load().unwrap_or_default().clipboard.keeps;
            let again = keeper.shelf.lock().hears(news, most as usize);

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
            unless_typed: "What was copied. Choose it to paste it again",
            nothing: "Nothing of the kind was copied",
            is_in_two_lines: true,
        })
    }

    fn commands(&self) -> Vec<Command<Message>> {
        let forget = (self.kept.len() > 1).then(|| {
            Command::new(
                Icon::Trash,
                "Forget all of it but the last",
                Message::Forget,
            )
        });

        self.kept
            .iter()
            .enumerate()
            .map(|(place, kept)| command_of(place, &kept.what))
            .chain(forget)
            .collect()
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Forget => self.keeper.shelf.lock().forget(),

            Message::Take(place) => {
                let copied = &self.kept[place].copied;

                self.keeper.shelf.lock().takes_out(copied);
                self.keeper.give(copied);
            }
        }

        desk.close();
    }
}

fn command_of(place: usize, what: &What) -> Command<Message> {
    let means = Message::Take(place);

    match what {
        What::Text { line, lines: 1 } => Command::new(Icon::Pencil, line, means),

        What::Text { line, lines } => {
            Command::new(Icon::Pencil, line, means).about(format!("{lines} lines"))
        }

        What::Files {
            first,
            others: 0,
            seen,
        } => Command::new(Icon::File, first, means).pictured(seen.clone()),

        What::Files { first, others, .. } => {
            Command::new(Icon::File, first, means).about(format!("and {others} more"))
        }

        What::Picture { seen, size } => Command::new(Icon::Look, "A picture", means)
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
            ready.run(History {
                kept,
                keeper: Arc::clone(keeper),
            })?;
        }
    }
}
