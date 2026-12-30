use std::{env, thread};

use vde_config::Settings;
use vde_core::{Chord, Size};
use vde_theme::{Appearance, Theme};
use vde_wayland::{Opening, Wire};
use vde_widgets::{Asked, Book, Entry, Icon, TabId, Tabs};

use crate::{
    desk::Desk,
    element::Element,
    error::{Error, Result},
    window::Window,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Window,
    Shell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabAsked {
    Open,
    Focus(TabId),
    Close(TabId),
    Move(TabId, usize),
    OpenTheSettings,
    LeaveTheSettings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command<M> {
    pub icon: Icon,
    pub name: String,
    pub about: String,
    pub chord: Option<Chord>,
    pub means: M,
}

pub trait App {
    type Message: Clone;

    fn title(&self) -> String;

    fn view(&self) -> Element<Self::Message>;

    fn update(&mut self, message: Self::Message, desk: &mut Desk<Self::Message>);

    fn page(&self) -> String {
        String::new()
    }

    fn begin(&mut self, _desk: &mut Desk<Self::Message>) {}

    fn place(&self) -> Place {
        Place::Window
    }

    fn size(&self) -> Size {
        Size {
            width: 800,
            height: 560,
        }
    }

    fn least_size(&self) -> Size {
        Size {
            width: 320,
            height: 200,
        }
    }

    fn appearance(&self) -> Option<Appearance> {
        None
    }

    fn theme(&self, appearance: Appearance) -> Theme {
        Theme::of(appearance)
    }

    fn commands(&self) -> Vec<Command<Self::Message>> {
        Vec::new()
    }

    fn has_settings(&self) -> bool {
        false
    }

    fn tabs(&self) -> Option<&Tabs> {
        None
    }

    fn tab_asked(&mut self, _asked: TabAsked, _desk: &mut Desk<Self::Message>) {}

    fn book(&self) -> Option<&dyn Book> {
        None
    }

    fn book_asked(&mut self, _asked: Asked, _desk: &mut Desk<Self::Message>) {}
}

impl<M> Command<M> {
    pub fn new(icon: Icon, name: impl Into<String>, means: M) -> Self {
        Self {
            icon,
            name: name.into(),
            about: String::new(),
            chord: None,
            means,
        }
    }

    #[must_use]
    pub fn on(self, chord: Chord) -> Self {
        Self {
            chord: Some(chord),
            ..self
        }
    }

    #[must_use]
    pub fn about(self, about: impl Into<String>) -> Self {
        Self {
            about: about.into(),
            ..self
        }
    }
}

impl<M> From<Command<M>> for Entry<M> {
    fn from(command: Command<M>) -> Self {
        Self {
            means: command.means,
            icon: command.icon,
            text: command.name,
            about: command.about,
            chords: command.chord.iter().map(ToString::to_string).collect(),
            marked: None,
        }
    }
}

pub fn run<A: App>(app: A) -> Result<()> {
    if app.place() == Place::Shell {
        return Err(Error::NoPlaceYet { title: app.title() });
    }

    let settings = Settings::load()?;
    let name = env::current_exe()
        .ok()
        .and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let title = app.title();

    let wire = Wire::reached(|work| {
        thread::spawn(work);
    })?;
    let opened = vde_wayland::Window::open(
        &wire,
        Opening {
            app_id: &name,
            title: &title,
            token: env::var("XDG_ACTIVATION_TOKEN").ok(),
            hung: None,
        },
    )?;

    Window::new(app, settings.appearance, opened)?.run()
}
