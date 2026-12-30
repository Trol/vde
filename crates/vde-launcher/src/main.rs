mod error;

use std::{process::ExitCode, sync::Arc, thread};

use parking_lot::Mutex;
use vde_core::Picture;
use vde_programs::{Entry, Icons, Kind};
use vde_toolkit::{
    App, Asking, Command, Desk, Element, Place, Ready, theme::Appearance, wayland::Summons,
    widgets::Icon,
};

use crate::error::Result;

type Shelf = Arc<Mutex<Option<(bool, Icons)>>>;

struct Launcher {
    programs: Vec<Entry>,
    pictures: Vec<Option<Picture>>,
    shelf: Shelf,
    is_dark: bool,
}

#[derive(Clone, Debug)]
enum Message {
    Start(usize),
    Pictured(Vec<Option<Picture>>),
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
        let (post, shelf) = (desk.post(), Arc::clone(&self.shelf));
        let (programs, is_dark) = (self.programs.clone(), self.is_dark);

        thread::spawn(move || {
            post.send(Message::Pictured(pictures_of(&programs, &shelf, is_dark)))
        });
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
                    .pictured(self.pictures.get(place).cloned().flatten())
            })
            .collect()
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        let place = match message {
            Message::Start(place) => place,

            Message::Pictured(pictures) => {
                self.pictures = pictures;
                desk.picture_the_commands();
                return;
            }
        };

        match vde_programs::start(&self.programs[place]) {
            Ok(()) => desk.close(),

            Err(error) => {
                desk.say(error.to_string());
                desk.show_the_commands();
            }
        }
    }
}

fn pictures_of(programs: &[Entry], shelf: &Shelf, is_dark: bool) -> Vec<Option<Picture>> {
    const SIDE: u32 = 48;

    let mut shelf = shelf.lock();
    let (_, icons) = match shelf.take_if(|(of_the_dark, _)| *of_the_dark == is_dark) {
        Some(known) => shelf.insert(known),
        None => shelf.insert((is_dark, Icons::here(is_dark))),
    };

    programs
        .iter()
        .map(|entry| icons.drawn(entry.icon.as_deref()?, SIDE))
        .collect()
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
    let shelf = Shelf::default();
    let filled = Arc::clone(&shelf);
    let is_dark = || ready.settings().appearance == Appearance::Dark;
    let was_dark = is_dark();

    thread::spawn(move || pictures_of(&vde_programs::all(), &filled, was_dark));

    loop {
        summons.wait()?;
        ready.run(Launcher {
            programs: vde_programs::all(),
            pictures: Vec::new(),
            shelf: Arc::clone(&shelf),
            is_dark: is_dark(),
        })?;
    }
}
