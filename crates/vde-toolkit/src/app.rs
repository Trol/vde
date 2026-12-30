use std::{env, sync::mpsc::channel, thread};

use vde_config::Settings;
use vde_core::{Chord, Edge, Size};
use vde_theme::{Appearance, Theme};
use vde_wayland::{Opening, Screen, Station, Wire};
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
    Panel {
        edge: Edge,
        thickness: u32,
    },
    Wallpaper,
    NoneYet,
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

impl Place {
    fn station<A: App>(self, app: &A) -> Result<Option<Station>> {
        match self {
            Self::Window => Ok(None),
            Self::Panel { edge, thickness } => Ok(Some(Station::Panel { edge, thickness })),
            Self::Wallpaper => Ok(Some(Station::Wallpaper)),
            Self::NoneYet => Err(Error::NoPlaceYet { title: app.title() }),
        }
    }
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
    let station = app.place().station(&app)?;
    let settings = Settings::load()?;
    let wire = reached()?;

    let screen = match station {
        Some(_) => Some(*wire.screens()?.first().ok_or(Error::NoScreen)?),
        None => None,
    };

    opened(app, settings.appearance, &wire, station.zip(screen))
}

pub fn run_on_every_screen<A: App + 'static>(made: fn() -> A) -> Result<()> {
    let settings = Settings::load()?;
    let wire = reached()?;
    let screens = wire.screens()?;
    let (ends, ended) = channel();

    for screen in screens {
        let (wire, ends) = (wire.clone(), ends.clone());

        thread::spawn(move || {
            let app = made();
            let done = app.place().station(&app).and_then(|station| {
                let at = station.map(|station| (station, screen));

                opened(app, settings.appearance, &wire, at)
            });

            ends.send(done)
        });
    }

    drop(ends);
    ended.recv().unwrap_or(Err(Error::NoScreen))
}

fn reached() -> Result<Wire> {
    let wire = Wire::reached(|work| {
        thread::spawn(work);
    })?;

    Ok(wire)
}

fn opened<A: App>(
    app: A,
    appearance: Appearance,
    wire: &Wire,
    station: Option<(Station, Screen)>,
) -> Result<()> {
    let name = env::current_exe()
        .ok()
        .and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let title = app.title();
    let opening = Opening {
        app_id: &name,
        title: &title,
        token: env::var("XDG_ACTIVATION_TOKEN").ok(),
        hung: None,
    };

    let Some((station, screen)) = station else {
        let window = vde_wayland::Window::open(wire, opening)?;

        return Window::new(app, appearance, window)?.run();
    };
    let part = vde_wayland::Window::station(wire, opening, station, screen)?;

    Window::new(app, appearance, part)?.run()?;
    Err(Error::ScreenGone { title })
}
