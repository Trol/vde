mod clock;
mod error;

use std::process::ExitCode;

use vde_core::Edge;
use vde_toolkit::{App, Desk, Element, Place, Tone};

use crate::{
    clock::{Clock, Told},
    error::{Error, Result},
};

struct Panel {
    told: Told,
    clock: Option<Clock>,
}

#[derive(Clone, Debug)]
enum Message {
    Told(Told),
}

impl App for Panel {
    type Message = Message;

    fn title(&self) -> String {
        "Panel".to_owned()
    }

    fn place(&self) -> Place {
        Place::Panel {
            edge: Edge::Bottom,
            thickness: 36,
        }
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let post = desk.post();

        if let Some(clock) = self.clock.take() {
            clock.tell_every_minute(move |told| post.send(Message::Told(told)));
        }
    }

    fn view(&self) -> Element<Message> {
        Element::row(vec![
            Element::Spread,
            Element::toned(&self.told.day, Tone::Faint),
            Element::text(&self.told.time),
        ])
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {
            Message::Told(told) => self.told = told,
        }
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-panel", done())
}

fn done() -> Result<()> {
    let clock = Clock::new().map_err(|source| Error::NoClock { source })?;

    vde_toolkit::run(Panel {
        told: Told::now(),
        clock: Some(clock),
    })?;
    Ok(())
}
