mod error;
mod icons;
mod programs;
mod switcher;
mod words;

use std::{
    collections::HashMap,
    env,
    process::ExitCode,
    rc::Rc,
    sync::{Arc, mpsc::channel},
    thread,
};

use parking_lot::Mutex;
use vde_core::{Chord, Key, Modifiers, Picture};
use vde_programs::{Dress, Entry, Icons, Kind, Shelf, Used};
use vde_toolkit::{
    App, Asking, Command, Desk, Element, Place, Ready,
    config::{Page, Settings},
    theme::Appearance,
    wayland::{Choosing, Summons, Switches, Switching, token_to_come_to_the_front},
    widgets::Icon,
};
use vde_words::common;

use crate::{error::Result, programs::Programs, switcher::Pictures};

const CHOOSES: &str = "--choose";

struct Launcher {
    is_choosing: bool,
    is_starting: bool,
    wanted: Vec<String>,
    kept: Programs,
    programs: Vec<Entry>,
    pictures: HashMap<String, Picture>,
    shelf: Arc<Mutex<Shelf>>,
    settings: Rc<Settings>,
}

enum Wish {
    Start,
    Switch(Switching),
}

#[derive(Clone, Debug)]
enum Message {
    Start(String),
    OpenThePage(Page),
    Read(Arc<Vec<Entry>>),
    Pictured(HashMap<String, Picture>),
    Started(Option<String>),
    Leave,
}

impl Launcher {
    fn new(
        is_choosing: bool,
        wanted: Vec<String>,
        kept: Programs,
        shelf: Arc<Mutex<Shelf>>,
        settings: Rc<Settings>,
    ) -> Self {
        let programs = offered(&wanted, &kept.known());

        Self {
            is_choosing,
            is_starting: false,
            wanted,
            kept,
            programs,
            pictures: HashMap::new(),
            shelf,
            settings,
        }
    }

    fn draw_the_pictures(&self, desk: &Desk<Message>) {
        let (post, shelf) = (desk.post(), Arc::clone(&self.shelf));
        let programs = self.programs.clone();
        let dress = dress_of(&self.settings);

        thread::spawn(move || {
            let mut shelf = shelf.lock();

            let icons = shelf.icons(&dress);

            post.send(Message::Pictured(pictures_of(&programs, icons)))
        });
    }

    fn start(
        &mut self,
        program: impl FnOnce() -> Option<Entry> + Send + 'static,
        desk: &Desk<Message>,
    ) {
        let post = desk.post();

        self.is_starting = true;
        thread::spawn(move || {
            let why = program().and_then(|program| {
                vde_programs::start(&program, &vde_toolkit::said_to_a_new_program())
                    .err()
                    .map(|error| error.to_string())
            });

            post.send(Message::Started(why))
        });
    }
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
        let post = desk.post();

        self.kept.read_anew(move |all| {
            post.send(Message::Read(all));
        });
        self.draw_the_pictures(desk);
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
        if self.is_starting {
            return vec![
                Command::new(Icon::Close, common::close(), Message::Leave)
                    .on(Chord::new(Modifiers::NONE, Key::Escape)),
            ];
        }

        let pages = Page::all().filter(|_| !self.is_choosing).map(|page| {
            Command::new(Icon::Settings, page.name(), Message::OpenThePage(page))
                .about(page.about())
                .sorted_as(words::sort_setting())
        });

        self.programs
            .iter()
            .map(|entry| {
                Command::new(
                    icon_of(entry.kind),
                    &entry.name,
                    Message::Start(entry.id.clone()),
                )
                .about(&entry.about)
                .pictured(self.pictures.get(&entry.id).cloned())
                .sorted_as(words::sort_program())
            })
            .chain(pages)
            .collect()
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Start(_) | Message::OpenThePage(_) if self.is_starting => {}

            Message::Start(id) => {
                let Some(program) = self.programs.iter().find(|entry| entry.id == id).cloned()
                else {
                    return;
                };

                if self.is_choosing {
                    say_which(&program);
                    desk.close();
                    return;
                }

                self.start(move || Some(program), desk);
            }

            Message::OpenThePage(page) => self.start(
                move || {
                    let mut settings = vde_programs::own("vde-settings")?;

                    settings.command = format!("{} --page \"{}\"", settings.command, page.id());
                    Some(settings)
                },
                desk,
            ),

            Message::Read(all) => {
                let programs = offered(&self.wanted, &all);

                if programs != self.programs {
                    self.programs = programs;
                    self.draw_the_pictures(desk);
                    desk.renew_the_commands();
                }
            }

            Message::Pictured(pictures) => {
                self.pictures.extend(pictures);
                desk.picture_the_commands();
            }

            Message::Started(None) | Message::Leave => desk.close(),

            Message::Started(Some(why)) => {
                self.is_starting = false;
                desk.say(why);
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

fn offered(ids: &[String], programs: &[Entry]) -> Vec<Entry> {
    let place = |entry: &Entry| ids.iter().position(|id| *id == entry.id);

    let mut offered: Vec<Entry> = programs
        .iter()
        .filter(|entry| place(entry).is_some())
        .cloned()
        .collect();

    offered.sort_by_key(place);

    if offered.is_empty() {
        programs.to_vec()
    } else {
        offered
    }
}

fn programs_here() -> Vec<Entry> {
    most_used_first(vde_programs::all())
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

fn pictures_of(programs: &[Entry], icons: &mut Icons) -> HashMap<String, Picture> {
    const SIDE: u32 = 48;

    programs
        .iter()
        .filter_map(|entry| {
            let picture = icons.drawn(entry.icon.as_deref()?, SIDE)?;

            Some((entry.id.clone(), picture))
        })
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

        return Ok(ready.run(Launcher::new(
            true,
            said.collect(),
            Programs::read_by(programs_here),
            Arc::default(),
            ready.settings(),
        ))?);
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
    let kept = Programs::read_by(programs_here);
    let pictures = Pictures::default();

    icons::are_found(Arc::clone(&shelf), kept.clone())?;
    kept.read_anew(move |all| {
        thread::spawn(move || {
            let mut shelf = filled.lock();

            pictures_of(&all, shelf.icons(&dress))
        });
    });

    for wish in wishes {
        match wish? {
            Wish::Start => ready.run(Launcher::new(
                false,
                Vec::new(),
                kept.clone(),
                Arc::clone(&shelf),
                ready.settings(),
            ))?,

            Wish::Switch(switching) => switcher::show(
                switching,
                ready.settings().windows.switcher,
                switcher::Faces {
                    pictures: pictures.clone(),
                    programs: kept.clone(),
                    shelf: Arc::clone(&shelf),
                    dress: dress_of(&ready.settings()),
                },
                &ready,
            )?,
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        rc::Rc,
        sync::{Arc, mpsc::channel},
        thread,
        time::Duration,
    };

    use vde_programs::Entry;
    use vde_toolkit::{App, Desk, Wish, config::Settings};

    use super::{Launcher, Message, Programs};

    const PATIENCE: Duration = Duration::from_secs(10);

    fn told(launcher: &Launcher) -> Vec<String> {
        launcher
            .commands()
            .into_iter()
            .filter(|command| matches!(command.means, Message::Start(_)))
            .map(|command| command.name)
            .collect()
    }

    #[test]
    fn it_opens_with_what_it_knows_while_the_programs_are_read_anew() {
        let (go_on, waits) = channel::<()>();
        let kept = Programs::read_by(move || {
            let _ = waits.recv();

            vec![Entry::of_a_command("Mail".to_owned(), "mail".to_owned())]
        });
        let (opened, is_open) = channel();

        thread::spawn(move || {
            let mut launcher = Launcher::new(
                false,
                Vec::new(),
                kept,
                Arc::default(),
                Rc::new(Settings::default()),
            );
            let mut desk = Desk::default();

            launcher.begin(&mut desk);
            opened.send(told(&launcher)).unwrap();

            while told(&launcher).is_empty() {
                let message = desk.next_posted(PATIENCE).expect("the programs");

                launcher.update(message, &mut desk);
            }

            opened.send(told(&launcher)).unwrap();
        });

        assert_eq!(is_open.recv_timeout(PATIENCE), Ok(Vec::new()));

        go_on.send(()).unwrap();

        assert_eq!(is_open.recv_timeout(PATIENCE), Ok(vec!["Mail".to_owned()]));
    }

    #[test]
    fn a_program_is_started_off_the_thread_that_takes_the_keys() {
        let program = Entry::of_a_command("Gone".to_owned(), "/no/such/program".to_owned());
        let id = program.id.clone();
        let mut launcher = Launcher::new(
            false,
            Vec::new(),
            Programs::read_by(Vec::new),
            Arc::default(),
            Rc::new(Settings::default()),
        );
        let mut desk = Desk::default();

        launcher.programs = vec![program];
        launcher.update(Message::Start(id), &mut desk);

        assert!(launcher.is_starting);

        let started = desk.next_posted(PATIENCE).expect("how it went");

        assert!(matches!(started, Message::Started(Some(_))));

        launcher.update(started, &mut desk);

        assert!(!launcher.is_starting);
        assert!(!desk.wishes().contains(&Wish::Close));
    }
}
