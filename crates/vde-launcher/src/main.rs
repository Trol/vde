mod error;
mod icons;
mod switcher;
mod words;

use std::{
    env,
    process::ExitCode,
    rc::Rc,
    sync::{Arc, mpsc::channel},
    thread,
};

use parking_lot::Mutex;
use vde_core::Picture;
use vde_programs::{Dress, Entry, Icons, Kind, Shelf, Used};
use vde_toolkit::{
    App, Asking, Command, Desk, Element, Place, Ready,
    config::{Page, Settings},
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
    OpenThePage(Page),
    Pictured(Vec<Option<Picture>>),
}

impl App for Launcher {
    type Message = Message;

    fn title(&self) -> String {
        words::launcher().to_owned()
    }

    fn place(&self) -> Place {
        Place::Overlay
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let (post, shelf) = (desk.post(), Arc::clone(&self.shelf));
        let programs = self.programs.clone();
        let dress = dress_of(&self.settings);

        thread::spawn(move || {
            let mut shelf = shelf.lock();

            let icons = shelf.icons(&dress);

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
                words::which_program()
            } else {
                words::search_programs()
            },
            nothing: if self.is_choosing {
                words::no_program()
            } else {
                words::nothing_called_that()
            },
            is_in_two_lines: true,
            hangs_at: None,
        })
    }

    fn commands(&self) -> Vec<Command<Message>> {
        let pages = Page::all().filter(|_| !self.is_choosing).map(|page| {
            Command::new(Icon::Settings, page.name(), Message::OpenThePage(page))
                .about(page.about())
                .sorted_as(words::sort_setting())
        });

        self.programs
            .iter()
            .enumerate()
            .map(|(place, entry)| {
                Command::new(icon_of(entry.kind), &entry.name, Message::Start(place))
                    .about(&entry.about)
                    .pictured(self.pictures.get(place).cloned().flatten())
                    .sorted_as(words::sort_program())
            })
            .chain(pages)
            .collect()
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        let program = match message {
            Message::Start(place) => self.programs[place].clone(),

            Message::OpenThePage(page) => {
                let Some(mut settings) = vde_programs::own("vde-settings") else {
                    return;
                };

                settings.command = format!("{} --page \"{}\"", settings.command, page.name());
                settings
            }

            Message::Pictured(pictures) => {
                self.pictures = pictures;
                desk.picture_the_commands();
                return;
            }
        };

        if self.is_choosing {
            say_which(&program);
            desk.close();
            return;
        }

        match vde_programs::start(&program, &vde_toolkit::said_to_a_new_program()) {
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

fn dress_of(settings: &Settings) -> Dress {
    Dress {
        theme: settings.icons.theme.clone(),
        folders: settings.folders(),
        is_on_dark: settings.appearance == Appearance::Dark,
        accent: Some(settings.accent_on_dark()),
    }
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
    vde_toolkit::config::speak();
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
            let wish = summons.wait().map(|_| Wish::Start);
            let is_over = wish.is_err();

            if is_asked.send(wish).is_err() || is_over {
                return;
            }
        }
    });

    let ready = Ready::new()?;
    let shelf = Arc::<Mutex<Shelf>>::default();
    let filled = Arc::clone(&shelf);
    let dress = dress_of(&ready.settings());
    let mut pictures = Pictures::default();

    icons::are_found(Arc::clone(&shelf))?;
    thread::spawn(move || {
        let mut shelf = filled.lock();

        pictures_of(&vde_programs::all(), shelf.icons(&dress))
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
                let dress = dress_of(&ready.settings());
                let mut shelf = shelf.lock();

                switcher::show(
                    switching,
                    ready.settings().windows.switcher,
                    &mut pictures,
                    shelf.icons(&dress),
                    &ready,
                )?;
            }
        }
    }

    Ok(())
}
