mod clock;
mod error;

use std::process::ExitCode;

use vde_core::Edge;
use vde_toolkit::{
    App, Desk, Element, Item, Place, Ready, Tone,
    config::Settings,
    wayland::{Bell, OpenWindow, OpenWindows},
    widgets::Icon,
};

use crate::{
    clock::{Clock, Told},
    error::{Error, Result},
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
}

#[derive(Clone, Debug)]
enum Message {
    Told(Told),
    Open(Vec<OpenWindow>),
    Pressed(OpenWindow),
    Launch,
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
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let Some(Sources { clock, windows }) = self.sources.take() else {
            return;
        };
        let (of_the_clock, of_windows) = (desk.post(), desk.post());

        clock.tell_every_minute(move |told| of_the_clock.send(Message::Told(told)));
        windows.tell(move |open| of_windows.send(Message::Open(open)));
    }

    fn view(&self) -> Element<Message> {
        let clock = [
            Element::toned(&self.told.day, Tone::Faint),
            Element::text(&self.told.time),
        ];

        let launcher = Element::icon(Icon::Search, Some(Message::Launch));

        let windows = self.open.iter().map(button_of);

        if self.is_upright() {
            Element::column(
                [launcher, Element::row(clock.into())]
                    .into_iter()
                    .chain(windows)
                    .collect(),
            )
        } else {
            Element::row(
                std::iter::once(launcher)
                    .chain(windows)
                    .chain([Element::Spread])
                    .chain(clock)
                    .collect(),
            )
        }
    }

    fn update(&mut self, message: Message, _: &mut Desk<Message>) {
        match message {
            Message::Told(told) => self.told = told,
            Message::Open(open) => self.open = open,
            Message::Pressed(window) if window.is_active => window.minimize(),
            Message::Pressed(window) => window.activate(),
            Message::Launch => self.bell.ring(),
        }
    }
}

impl Panel {
    const fn is_upright(&self) -> bool {
        matches!(self.edge, Edge::Left | Edge::Right)
    }
}

fn button_of(window: &OpenWindow) -> Element<Message> {
    const WIDEST: f32 = 200.0;

    let item = Item {
        icon: None,
        text: name_of(&window.title, &window.app_id).to_owned(),
        tone: if window.is_minimized {
            Tone::Faint
        } else {
            Tone::Plain
        },
        about: String::new(),
        is_chosen: window.is_active,
        means: Some(Message::Pressed(window.clone())),
        menu: None,
    };

    Element::at_most(WIDEST, Element::Item(item))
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
            edge: ready.settings().panel.edge,
            sources: Some(sources),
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
