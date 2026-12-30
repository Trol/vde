mod error;
mod switcher;

use std::{
    env,
    process::ExitCode,
    rc::Rc,
    sync::{Arc, mpsc::channel},
    thread,
};

use parking_lot::Mutex;
use vde_core::Picture;
use vde_programs::{Entry, Icons, Kind, Shelf, Used};
use vde_toolkit::{
    App, Asking, Command, Desk, Element, Place, Ready,
    config::Settings,
    theme::Appearance,
    wayland::{Choosing, Summons, Switches, Switching, token_to_come_to_the_front},
    widgets::Icon,
};

use crate::{error::Result, switcher::Pictures};

const CHOOSES: &str = "--choose";

struct Launcher {
    is_choosing: bool,
    programs: Vec<Entry>,
    pictures: Vec<Option<Picture>>,
    shelf: Arc<Mutex<Shelf>>,
    settings: Rc<Settings>,
}

enum Wish {
    Start,
    Switch(Switching),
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
        let programs = self.programs.clone();
        let (theme, is_dark) = icons_of(&self.settings);

        thread::spawn(move || {
            let mut shelf = shelf.lock();
            let icons = shelf.icons(theme.as_deref(), is_dark);

            post.send(Message::Pictured(pictures_of(&programs, icons)))
        });
        desk.show_the_commands();
    }

    fn view(&self) -> Element<Message> {
        Element::Spread
    }

    fn asks_for_a_command_by(&self) -> Option<Asking> {
        Some(Asking {
            unless_typed: if self.is_choosing {
                "Which program should open it?"
            } else {
                "Type the name of a program"
            },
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

        if self.is_choosing {
            say_which(&self.programs[place]);
            desk.close();
            return;
        }

        match vde_programs::start(&self.programs[place], &vde_toolkit::said_to_a_new_program()) {
            Ok(()) => desk.close(),

            Err(error) => {
                desk.say(error.to_string());
                desk.show_the_commands();
            }
        }
    }
}

fn say_which(program: &Entry) {
    println!("{}", program.id);

    if let Some(token) = token_to_come_to_the_front() {
        println!("{token}");
    }
}

fn offered(ids: &[String]) -> Vec<Entry> {
    let programs = most_used_first(vde_programs::all());
    let place = |entry: &Entry| ids.iter().position(|id| *id == entry.id);
    let mut offered: Vec<Entry> = programs
        .iter()
        .filter(|entry| place(entry).is_some())
        .cloned()
        .collect();

    offered.sort_by_key(place);

    if offered.is_empty() {
        programs
    } else {
        offered
    }
}

fn most_used_first(mut programs: Vec<Entry>) -> Vec<Entry> {
    let used = Used::load();

    programs.sort_by(|one, other| {
        used.weight_of(&other.id)
            .total_cmp(&used.weight_of(&one.id))
    });
    programs
}

fn icons_of(settings: &Settings) -> (Option<String>, bool) {
    (
        settings.icons.theme.clone(),
        settings.appearance == Appearance::Dark,
    )
}

fn pictures_of(programs: &[Entry], icons: &mut Icons) -> Vec<Option<Picture>> {
    const SIDE: u32 = 48;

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
    let mut said = env::args().skip(1);

    if said.next().as_deref() == Some(CHOOSES) {
        let ready = Ready::new()?;

        return Ok(ready.run(Launcher {
            is_choosing: true,
            programs: offered(&said.collect::<Vec<_>>()),
            pictures: Vec::new(),
            shelf: Arc::default(),
            settings: ready.settings(),
        })?);
    }

    let mut summons = Summons::awaited(Choosing::BySearch)?;
    let (says, wishes) = channel();
    let is_asked = says.clone();

    Switches::watched()?.tell(move |switching| {
        let _ = says.send(Ok(Wish::Switch(switching)));
    });
    thread::spawn(move || {
        loop {
            let wish = summons.wait().map(|()| Wish::Start);
            let is_over = wish.is_err();

            if is_asked.send(wish).is_err() || is_over {
                return;
            }
        }
    });

    let ready = Ready::new()?;
    let shelf = Arc::<Mutex<Shelf>>::default();
    let filled = Arc::clone(&shelf);
    let (theme, is_dark) = icons_of(&ready.settings());
    let mut pictures = Pictures::default();

    thread::spawn(move || {
        let mut shelf = filled.lock();

        pictures_of(&vde_programs::all(), shelf.icons(theme.as_deref(), is_dark))
    });

    for wish in wishes {
        match wish? {
            Wish::Start => {
                pictures.forget();
                ready.run(Launcher {
                    is_choosing: false,
                    programs: most_used_first(vde_programs::all()),
                    pictures: Vec::new(),
                    shelf: Arc::clone(&shelf),
                    settings: ready.settings(),
                })?;
            }

            Wish::Switch(switching) => {
                let (theme, is_dark) = icons_of(&ready.settings());
                let mut shelf = shelf.lock();

                switcher::show(
                    switching,
                    &mut pictures,
                    shelf.icons(theme.as_deref(), is_dark),
                    &ready,
                )?;
            }
        }
    }

    Ok(())
}
