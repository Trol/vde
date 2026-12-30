mod clock;
mod error;
mod faces;
mod status;

use std::{process::ExitCode, rc::Rc};

use vde_core::{Edge, Picture};
use vde_toolkit::{
    App, Desk, Element, Item, Menus, Place, Ready, Tone,
    config::Settings,
    theme::Appearance,
    wayland::{Bell, OpenWindow, OpenWindows},
    widgets::{Entry, Icon},
};

use crate::{
    clock::{Clock, Told},
    error::{Error, Result},
    faces::Faces,
    status::{News, Status},
};

struct Sources {
    clock: Clock,
    windows: OpenWindows,
}

struct Panel {
    told: Told,
    open: Vec<OpenWindow>,
    sources: Option<Sources>,
    bell: Bell,
    edge: Edge,
    faces: Option<Faces>,
    appearance: Appearance,
    status: Status,
}

#[derive(Clone, Debug)]
enum Message {
    Told(Told),
    Open(Vec<OpenWindow>),
    Pressed(OpenWindow),
    Close(OpenWindow),
    Launch,
    Found(String, Option<Picture>),
    Heard(News),
    MuteOrNot,
    Turned(i32),
}

impl App for Panel {
    type Message = Message;

    fn title(&self) -> String {
        "Panel".to_owned()
    }

    fn place(&self) -> Place {
        Place::Panel {
            edge: self.edge,
            thickness: if self.is_upright() { 170 } else { 42 },
        }
    }

    fn settled(&mut self, settings: &Settings, desk: &mut Desk<Message>) {
        if settings.panel.edge != self.edge {
            desk.close();
        }

        if self.faces.is_none() || settings.appearance != self.appearance {
            let post = desk.post();
            let is_dark = settings.appearance == Appearance::Dark;

            self.appearance = settings.appearance;
            self.faces = Some(Faces::found_by(is_dark, move |app_id, face| {
                post.send(Message::Found(app_id, face))
            }));
            self.look_for_faces();
        }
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
        let clock = [
            Element::toned(&self.told.day, Tone::Faint),
            Element::text(&self.told.time),
        ];

        let launcher = Element::icon(Icon::Search, Some(Message::Launch));

        let windows = self.open.iter().map(|window| self.button_of(window));

        if self.is_upright() {
            Element::column(
                [
                    launcher,
                    Element::row(clock.into()),
                    Element::row(self.status.signs()),
                ]
                .into_iter()
                .chain(windows)
                .collect(),
            )
        } else {
            Element::row(
                std::iter::once(launcher)
                    .chain(windows)
                    .chain([Element::Spread])
                    .chain(self.status.signs())
                    .chain(clock)
                    .collect(),
            )
        }
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {
            Message::Told(told) => self.told = told,
            Message::Open(open) => {
                self.open = open;
                self.look_for_faces();
            }

            Message::Found(app_id, face) => {
                if let Some(faces) = &mut self.faces {
                    faces.learn(app_id, face);
                }
            }

            Message::Pressed(window) if window.is_active => window.minimize(),
            Message::Pressed(window) => window.activate(),
            Message::Close(window) => window.close(),
            Message::Heard(news) => self.status.hear(news),
            Message::MuteOrNot => self.status.mute_or_not(),
            Message::Turned(down) => self.status.turn_the_sound(down),
            Message::Launch => self.bell.ring(),
        }
    }
}

impl Panel {
    fn look_for_faces(&mut self) {
        if let Some(faces) = &mut self.faces {
            faces.look_for(self.open.iter().map(|window| window.app_id.as_str()));
        }
    }

    const fn is_upright(&self) -> bool {
        matches!(self.edge, Edge::Left | Edge::Right)
    }

    fn button_of(&self, window: &OpenWindow) -> Element<Message> {
        const WIDEST: f32 = 200.0;

        let item = Item {
            icon: None,
            picture: self
                .faces
                .as_ref()
                .and_then(|faces| faces.of(&window.app_id)),
            text: name_of(&window.title, &window.app_id).to_owned(),
            tone: if window.is_minimized {
                Tone::Faint
            } else {
                Tone::Plain
            },
            about: String::new(),
            is_chosen: window.is_active,
            means: Some(Message::Pressed(window.clone())),
            menu: Some(menu_of(window.clone())),
        };

        Element::at_most(WIDEST, Element::Item(item))
    }
}

fn menu_of(window: OpenWindow) -> Menus<Message> {
    Rc::new(move || {
        let entry = |icon, text: &str, means| Entry {
            means,
            icon,
            text: text.to_owned(),
            about: String::new(),
            chords: Vec::new(),
            marked: None,
        };
        let (icon, text) = if window.is_active {
            (Icon::Minimize, "Minimize")
        } else {
            (Icon::Window, "Bring to the front")
        };

        vec![
            vec![entry(icon, text, Message::Pressed(window.clone()))],
            vec![entry(Icon::Close, "Close", Message::Close(window.clone()))],
        ]
    })
}

fn name_of<'a>(title: &'a str, app_id: &'a str) -> &'a str {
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
            appearance: ready.settings().appearance,
            edge: ready.settings().panel.edge,
            sources: Some(sources),
            status: Status::default(),
        })?;
    }
}

#[cfg(test)]
mod tests {
    use super::name_of;

    #[test]
    fn a_window_without_a_title_is_named_after_its_program() {
        assert_eq!(name_of("Notes", "org.example.editor"), "Notes");
        assert_eq!(name_of(" ", "org.example.editor"), "org.example.editor");
        assert_eq!(name_of("", ""), "Untitled");
    }
}
