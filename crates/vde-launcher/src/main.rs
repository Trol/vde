mod command;
mod entry;
mod error;
mod programs;

use std::process::ExitCode;

use vde_toolkit::{
    App, Asking, Command, Desk, Element, Place, Ready, wayland::Summons, widgets::Icon,
};

use crate::{
    entry::{Entry, Kind},
    error::Result,
};

struct Launcher {
    programs: Vec<Entry>,
}

#[derive(Clone, Copy, Debug)]
enum Message {
    Start(usize),
}

impl App for Launcher {
    type Message = Message;

    fn title(&self) -> String {
        "Launcher".to_owned()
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
            unless_typed: "Type the name of a program",
            nothing: "No program is called that",
        })
    }

    fn commands(&self) -> Vec<Command<Message>> {
        self.programs
            .iter()
            .enumerate()
            .map(|(place, entry)| {
                Command::new(icon_of(entry.kind), &entry.name, Message::Start(place))
                    .about(&entry.about)
            })
            .collect()
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        let Message::Start(place) = message;

        match command::start(&self.programs[place]) {
            Ok(()) => desk.close(),

            Err(error) => {
                desk.say(error.to_string());
                desk.show_the_commands();
            }
        }
    }
}

const fn icon_of(kind: Kind) -> Icon {
    match kind {
        Kind::Terminal => Icon::Terminal,
        Kind::Browser => Icon::Globe,
        Kind::Files => Icon::Folder,
        Kind::Settings => Icon::Settings,
        Kind::Writing => Icon::Pencil,
        Kind::Other => Icon::Window,
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-launcher", done())
}

fn done() -> Result<()> {
    let mut summons = Summons::awaited()?;
    let ready = Ready::new()?;

    loop {
        summons.wait()?;
        ready.run(Launcher {
            programs: programs::all(),
        })?;
    }
}
