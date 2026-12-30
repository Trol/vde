mod clock;
mod error;
mod faces;
mod stacks;
mod status;

use std::{process::ExitCode, rc::Rc};

use vde_core::Edge;
use vde_programs::Entry as Program;
use vde_toolkit::{
    App, Desk, Element, Item, Menus, Place, Ready, Text, Tile, Tone,
    config::{Buttons, Part, Settings},
    theme::Appearance,
    wayland::{Bell, OpenWindow, OpenWindows},
    widgets::{Entry, Icon},
};

use crate::{
    clock::{Clock, Told},
    error::{Error, Result},
    faces::{Faces, Known},
    stacks::{Belongs, Stack, stacks},
    status::{News, Status},
};

const UPRIGHT_WITH_NAMES: u32 = 170;
const UPRIGHT_WITH_ICONS: u32 = 48;

struct Sources {
    clock: Clock,
    windows: OpenWindows,
}

struct Panel {
    told: Told,
    open: Vec<OpenWindow>,
    sources: Option<Sources>,
    bell: Bell,
    settings: Settings,
    faces: Option<Faces>,
    status: Status,
}

#[derive(Clone, Debug)]
enum Message {
    Told(Told),
    Open(Vec<OpenWindow>),
    Pressed(OpenWindow),
    Close(Vec<OpenWindow>),
    Start(Box<Program>),
    Pin(String, bool),
    Launch,
    Found(String, Known),
    Heard(News),
    MuteOrNot,
    Turned(i32),
}

impl Belongs for OpenWindow {
    fn program(&self) -> &str {
        &self.app_id
    }
}

impl App for Panel {
    type Message = Message;

    fn title(&self) -> String {
        "Panel".to_owned()
    }

    fn place(&self) -> Place {
        place_for(&self.settings)
    }

    fn settled(&mut self, settings: &Settings, desk: &mut Desk<Message>) {
        if place_for(settings) != self.place() {
            desk.close();
        }

        if self.faces.is_none()
            || settings.appearance != self.settings.appearance
            || settings.icons != self.settings.icons
        {
            let post = desk.post();
            let is_dark = settings.appearance == Appearance::Dark;

            self.faces = Some(Faces::found_by(
                settings.icons.theme.clone(),
                is_dark,
                move |program, known| post.send(Message::Found(program, known)),
            ));
        }

        self.settings = settings.clone();
        self.look_for_faces();
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let Some(Sources { clock, windows }) = self.sources.take() else {
            return;
        };
        let (of_the_clock, of_windows) = (desk.post(), desk.post());
        clock.tell_every_minute(move |told| of_the_clock.send(Message::Told(told)));
        self.status.watch(&desk.post());
        windows.tell(move |open| of_windows.send(Message::Open(open)));
    }

    fn view(&self) -> Element<Message> {
        let parts = self
            .settings
            .panel
            .parts
            .iter()
            .flat_map(|part| self.shown(*part));

        if is_upright(&self.settings) {
            Element::column(parts.collect())
        } else {
            Element::row(parts.collect())
        }
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Told(told) => self.told = told,
            Message::Open(open) => {
                self.open = open;
                self.look_for_faces();
            }

            Message::Found(program, known) => {
                if let Some(faces) = &mut self.faces {
                    faces.learn(program, known);
                }
            }

            Message::Pressed(window) if window.is_active => window.minimize(),
            Message::Pressed(window) => window.activate(),
            Message::Close(windows) => windows.iter().for_each(OpenWindow::close),
            Message::Heard(news) => self.status.hear(news),
            Message::MuteOrNot => self.status.mute_or_not(),
            Message::Turned(down) => self.status.turn_the_sound(down),
            Message::Launch => self.bell.ring(),

            Message::Start(program) => {
                if let Err(error) = vde_programs::start(&program) {
                    desk.say(error.to_string());
                }
            }

            Message::Pin(program, is_pinned) => {
                if let Err(error) = self.pin(&program, is_pinned) {
                    desk.say(error.to_string());
                }
            }
        }
    }
}

impl Panel {
    fn look_for_faces(&mut self) {
        if let Some(faces) = &mut self.faces {
            let open = self.open.iter().map(|window| window.app_id.as_str());
            let pinned = self.settings.panel.pinned.iter().map(String::as_str);

            faces.look_for(pinned.chain(open));
        }
    }

    fn pin(&mut self, program: &str, is_pinned: bool) -> vde_toolkit::Result<()> {
        let mut settings = Settings::load()?;
        let pinned = &mut settings.panel.pinned;

        pinned.retain(|known| known != program);

        if is_pinned {
            pinned.push(program.to_owned());
        }

        settings.save()?;
        self.settings = settings;
        self.look_for_faces();
        Ok(())
    }

    fn shown(&self, part: Part) -> Vec<Element<Message>> {
        let is_upright = is_upright(&self.settings);
        let is_narrow = is_upright && !self.shows_names();
        let whole = |element| {
            if is_narrow {
                Element::middle(element)
            } else {
                element
            }
        };

        match part {
            Part::Start => {
                let start = Element::icon(Icon::Start, Some(Message::Launch));

                vec![whole(start.told("Programs"))]
            }

            Part::Windows => self
                .stacks()
                .iter()
                .map(|stack| self.button_of(stack))
                .collect(),
            Part::Space => vec![Element::Spread],

            Part::Signs => {
                let signs = self
                    .status
                    .signs(is_narrow)
                    .into_iter()
                    .map(whole)
                    .collect();

                if is_upright && !is_narrow {
                    vec![Element::row(signs)]
                } else {
                    signs
                }
            }

            Part::Day if is_narrow => Vec::new(),
            Part::Day => vec![Element::toned(&self.told.day, Tone::Faint)],

            Part::Time => vec![whole(Element::Text(Text {
                text: self.told.time.clone(),
                size: if is_narrow {
                    vde_toolkit::widgets::Size::Small
                } else {
                    vde_toolkit::widgets::Size::Plain
                },
                ..Text::default()
            }))],
        }
    }

    fn shows_names(&self) -> bool {
        self.settings.panel.buttons == Buttons::Names
    }

    fn stacks(&self) -> Vec<Stack<OpenWindow>> {
        let panel = &self.settings.panel;

        stacks(&self.open, &panel.pinned, panel.is_stacked, |program| {
            self.faces
                .as_ref()
                .map_or(program, |faces| faces.id_of(program))
                .to_owned()
        })
    }

    fn known(&self, stack: &Stack<OpenWindow>) -> Known {
        let of_the_window = stack.windows.first().map(|window| window.app_id.as_str());

        of_the_window
            .into_iter()
            .chain([stack.program.as_str()])
            .find_map(|program| self.faces.as_ref()?.of(program))
            .cloned()
            .unwrap_or_default()
    }

    fn button_of(&self, stack: &Stack<OpenWindow>) -> Element<Message> {
        const WIDEST: f32 = 200.0;
        const AROUND: u32 = 8;

        let known = self.known(stack);
        let name = name_of(stack, &known);
        let is_chosen = stack.windows.iter().any(|window| window.is_active);
        let means = match (stack.windows.as_slice(), &known.entry) {
            ([], Some(program)) => Some(Message::Start(Box::new(program.clone()))),
            ([window], _) => Some(Message::Pressed(window.clone())),
            _ => None,
        };
        let menu = menu_of(stack.clone(), known.entry.clone());

        if stack.windows.is_empty() || !self.shows_names() {
            return Element::Tile(Tile {
                name,
                icon: Icon::Window,
                picture: known.picture,
                side: (self.settings.panel.thick().max(least_of(&self.settings)) - AROUND) as f32,
                count: stack.windows.len(),
                is_chosen,
                means,
                menu: Some(menu),
            });
        }

        let count = stack.windows.len();
        let item = Item {
            icon: None,
            picture: known.picture,
            text: name,
            tone: if stack.windows.iter().all(|window| window.is_minimized) {
                Tone::Faint
            } else {
                Tone::Plain
            },
            about: if count > 1 {
                count.to_string()
            } else {
                String::new()
            },
            is_chosen,
            means,
            menu: Some(menu),
        };

        Element::at_most(WIDEST, Element::Item(item))
    }
}

fn least_of(settings: &Settings) -> u32 {
    if is_upright(settings) {
        UPRIGHT_WITH_ICONS
    } else {
        0
    }
}

const fn is_upright(settings: &Settings) -> bool {
    matches!(settings.panel.edge, Edge::Left | Edge::Right)
}

fn place_for(settings: &Settings) -> Place {
    let panel = &settings.panel;
    let least = match (is_upright(settings), panel.buttons) {
        (false, _) => 0,
        (true, Buttons::Names) => UPRIGHT_WITH_NAMES,
        (true, Buttons::Icons) => UPRIGHT_WITH_ICONS,
    };

    Place::Panel {
        edge: panel.edge,
        thickness: panel.thick().max(least),
    }
}

fn menu_of(stack: Stack<OpenWindow>, program: Option<Program>) -> Menus<Message> {
    Rc::new(move || {
        let entry = |icon, text: String, means| Entry {
            means,
            icon,
            text,
            about: String::new(),
            chords: Vec::new(),
            marked: None,
        };
        let windows = stack
            .windows
            .iter()
            .map(|window| {
                let (icon, text) = match stack.windows.as_slice() {
                    [_] if window.is_active => (Icon::Minimize, "Minimize".to_owned()),
                    [_] => (Icon::Window, "Bring to the front".to_owned()),
                    _ => (Icon::Window, title_of(window).to_owned()),
                };

                entry(icon, text, Message::Pressed(window.clone()))
            })
            .collect();
        let start = program.iter().map(|program| {
            let text = if stack.windows.is_empty() {
                "Open"
            } else {
                "Open another"
            };

            entry(
                Icon::Plus,
                text.to_owned(),
                Message::Start(Box::new(program.clone())),
            )
        });
        let pin = (stack.is_pinned || program.is_some()).then(|| {
            let text = if stack.is_pinned {
                "Take off the panel"
            } else {
                "Keep on the panel"
            };

            entry(
                Icon::Pin,
                text.to_owned(),
                Message::Pin(stack.program.clone(), !stack.is_pinned),
            )
        });
        let close = (!stack.windows.is_empty()).then(|| {
            let text = if stack.windows.len() > 1 {
                "Close all"
            } else {
                "Close"
            };

            entry(
                Icon::Close,
                text.to_owned(),
                Message::Close(stack.windows.clone()),
            )
        });

        [
            windows,
            start.chain(pin).collect(),
            close.into_iter().collect(),
        ]
        .into_iter()
        .filter(|group: &Vec<Entry<Message>>| !group.is_empty())
        .collect()
    })
}

fn name_of(stack: &Stack<OpenWindow>, known: &Known) -> String {
    match (stack.windows.as_slice(), known.name()) {
        ([window], _) => title_of(window),
        (_, Some(name)) => name,
        ([window, ..], None) => title_of(window),
        ([], None) => &stack.program,
    }
    .to_owned()
}

fn title_of(window: &OpenWindow) -> &str {
    first_said(&window.title, &window.app_id)
}

fn first_said<'a>(title: &'a str, app_id: &'a str) -> &'a str {
    [title, app_id]
        .into_iter()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .unwrap_or("Untitled")
}

fn main() -> ExitCode {
    vde_core::outcome("vde-panel", done())
}

fn done() -> Result<()> {
    let ready = Ready::new()?;

    loop {
        let sources = Sources {
            clock: Clock::new().map_err(|source| Error::NoClock { source })?,
            windows: OpenWindows::watched().map_err(vde_toolkit::Error::from)?,
        };

        ready.run(Panel {
            told: Told::now(),
            open: Vec::new(),
            bell: sources.windows.bell(),
            faces: None,
            settings: ready.settings().as_ref().clone(),
            sources: Some(sources),
            status: Status::default(),
        })?;
    }
}

#[cfg(test)]
mod tests {
    use vde_core::Edge;
    use vde_toolkit::{
        Place,
        config::{Buttons, Settings},
    };

    use super::{first_said, place_for};

    #[test]
    fn a_window_without_a_title_is_named_after_its_program() {
        assert_eq!(first_said("Notes", "org.example.editor"), "Notes");
        assert_eq!(first_said(" ", "org.example.editor"), "org.example.editor");
        assert_eq!(first_said("", ""), "Untitled");
    }

    #[test]
    fn an_upright_panel_is_as_wide_as_what_it_shows() {
        let thickness = |edge, buttons| {
            let mut settings = Settings::default();

            settings.panel.edge = edge;
            settings.panel.buttons = buttons;

            match place_for(&settings) {
                Place::Panel { thickness, .. } => thickness,
                _ => 0,
            }
        };

        assert_eq!(thickness(Edge::Bottom, Buttons::Icons), 42);
        assert_eq!(thickness(Edge::Left, Buttons::Icons), 48);
        assert_eq!(thickness(Edge::Left, Buttons::Names), 170);
    }
}
