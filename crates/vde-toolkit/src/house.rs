use std::{
    any::Any,
    fmt,
    path::PathBuf,
    result,
    sync::{
        Arc,
        mpsc::{Receiver, SendError, Sender, channel},
    },
    thread,
};

use parking_lot::Mutex;
use vde_config::Settings;
use vde_core::{address_of, path_of};
use vde_wayland::{Hung, Waker, Wire};
use vde_widgets::TabId;

use crate::{
    alone::{Alone, AskedAgain},
    app::{App, Ready, own_name, reached},
    error::{Error, Result},
    face::Views,
};

pub struct Parcel(Box<dyn Any + Send>);

#[derive(Debug)]
pub enum Arrival {
    Asked(String),
    Moved(Parcel),
}

#[derive(Debug)]
pub(crate) struct Travelling {
    pub tab: TabId,
    pub parcel: Parcel,
    pub views: Views,
}

#[derive(Debug)]
pub(crate) enum Knock {
    AskedFor {
        tab: TabId,
        by: RoomKey,
        place: usize,
        left: f32,
    },
    Arrives {
        travelling: Box<Travelling>,
        place: usize,
        left: Option<f32>,
    },
    IsNotGiven,
    ComeForward(String),
}

#[derive(Default)]
pub(crate) struct Newcomer {
    pub travelling: Option<Box<Travelling>>,
    pub said: String,
    pub token: Option<String>,
    pub hung: Option<Hung>,
    pub size: Option<(u32, u32)>,
    pub wire: Option<Wire>,
    pub from: Option<RoomKey>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomKey(u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct InTheAir {
    pub holder: RoomKey,
    pub tab: TabId,
    pub grab: f32,
}

struct Room {
    key: RoomKey,
    title: String,
    knocks: Sender<Knock>,
    waker: Option<Waker>,
}

#[derive(Default)]
struct Rooms {
    next: u64,
    lodged: Vec<Room>,
    in_the_air: Option<InTheAir>,
}

type Opens = dyn Fn(&House, Newcomer) -> bool + Send + Sync;
type Keeps = dyn Fn() -> Option<Leaving> + Send + Sync;

#[derive(Clone)]
pub(crate) struct House {
    rooms: Arc<Mutex<Rooms>>,
    opens: Arc<Opens>,
    keeps: Arc<Keeps>,
}

#[derive(Clone)]
pub struct Door(House);

#[derive(Debug)]
pub struct Stay {
    _leaving: Leaving,
}

pub(crate) struct Lodger {
    house: House,
    key: RoomKey,
    knocks: Receiver<Knock>,
}

struct Tenancy {
    is_closed: bool,
    open: usize,
}

#[derive(Debug)]
struct Leaving {
    ends: Sender<Result<()>>,
    end: Option<Result<()>>,
}

impl Parcel {
    pub fn of<T: Any + Send>(carried: T) -> Self {
        Self(Box::new(carried))
    }

    pub fn opened<T: Any>(self) -> Option<T> {
        self.0.downcast().ok().map(|carried| *carried)
    }
}

impl fmt::Debug for Parcel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Parcel")
    }
}

impl Door {
    pub fn opens(&self, said: String, token: Option<String>) -> bool {
        self.0.open(Newcomer {
            said,
            token,
            ..Newcomer::default()
        })
    }

    pub fn stays_without_a_window(&self) -> Option<Stay> {
        (self.0.keeps)().map(|leaving| Stay { _leaving: leaving })
    }
}

impl fmt::Debug for Door {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Door")
    }
}

impl House {
    pub fn opening_by(opens: impl Fn(&Self, Newcomer) -> bool + Send + Sync + 'static) -> Self {
        Self {
            rooms: Arc::default(),
            opens: Arc::new(opens),
            keeps: Arc::new(|| None),
        }
    }

    fn keeping_by(self, keeps: impl Fn() -> Option<Leaving> + Send + Sync + 'static) -> Self {
        Self {
            keeps: Arc::new(keeps),
            ..self
        }
    }

    pub fn door(&self) -> Door {
        Door(self.clone())
    }

    pub fn open(&self, newcomer: Newcomer) -> bool {
        (self.opens)(self, newcomer)
    }

    pub fn lodges(&self, title: &str, waker: Option<Waker>) -> Lodger {
        let (knocks, heard) = channel();
        let mut rooms = self.rooms.lock();

        let key = RoomKey(rooms.next);

        rooms.next += 1;
        rooms.lodged.push(Room {
            key,
            title: title.to_owned(),
            knocks,
            waker,
        });

        Lodger {
            house: self.clone(),
            key,
            knocks: heard,
        }
    }

    pub fn knocks_on(&self, key: RoomKey, knock: Knock) -> result::Result<(), Knock> {
        let rooms = self.rooms.lock();
        let Some(room) = rooms.lodged.iter().find(|room| room.key == key) else {
            return Err(knock);
        };

        room.knocks.send(knock).map_err(|SendError(knock)| knock)?;

        if let Some(waker) = &room.waker {
            waker.wake();
        }

        Ok(())
    }
}

impl Lodger {
    pub const fn key(&self) -> RoomKey {
        self.key
    }

    pub fn house(&self) -> &House {
        &self.house
    }

    pub fn lifts(&self, tab: TabId, grab: f32) {
        self.house.rooms.lock().in_the_air = Some(InTheAir {
            holder: self.key,
            tab,
            grab,
        });
    }

    pub fn lets_down(&self) {
        let key = self.key;

        self.house
            .rooms
            .lock()
            .in_the_air
            .take_if(|in_the_air| in_the_air.holder == key);
    }

    pub fn in_the_air(&self) -> Option<InTheAir> {
        self.house.rooms.lock().in_the_air
    }

    pub fn is_titled(&self, title: &str) {
        let mut rooms = self.house.rooms.lock();

        if let Some(room) = rooms.lodged.iter_mut().find(|room| room.key == self.key) {
            title.clone_into(&mut room.title);
        }
    }

    pub fn others(&self) -> Vec<(RoomKey, String)> {
        self.house
            .rooms
            .lock()
            .lodged
            .iter()
            .filter(|room| room.key != self.key)
            .map(|room| (room.key, room.title.clone()))
            .collect()
    }

    pub fn heard(&self) -> Vec<Knock> {
        self.knocks.try_iter().collect()
    }
}

impl Drop for Lodger {
    fn drop(&mut self) {
        self.lets_down();

        let key = self.key;

        self.house
            .rooms
            .lock()
            .lodged
            .retain(|room| room.key != key);
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        let _ = self.ends.send(self.end.take().unwrap_or(Ok(())));
    }
}

pub fn paths_as_said(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| address_of(path))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn paths_heard(said: &str) -> Vec<PathBuf> {
    said.lines().filter_map(path_of).collect()
}

pub fn run_in_a_house<A: App + 'static>(
    alone: Option<Alone>,
    said: String,
    made: impl Fn(Arrival) -> A + Send + Sync + 'static,
) -> Result<()> {
    let wire = reached()?;
    let made = Arc::new(made);
    let tenancy = Arc::new(Mutex::new(Tenancy {
        is_closed: false,
        open: 0,
    }));
    let (ends, ended) = channel();

    let counted = Arc::clone(&tenancy);
    let (kept, ends_of_the_kept) = (Arc::clone(&tenancy), ends.clone());

    let house = House::opening_by(move |house, newcomer| {
        let mut tenancy = counted.lock();

        if tenancy.is_closed {
            return false;
        }

        tenancy.open += 1;

        let (house, made) = (house.clone(), Arc::clone(&made));
        let leaving = Leaving {
            ends: ends.clone(),
            end: None,
        };

        thread::spawn(move || {
            let mut leaving = leaving;

            leaving.end = Some(shown(&house, newcomer, &*made));
        });
        true
    })
    .keeping_by(move || {
        let mut tenancy = kept.lock();

        if tenancy.is_closed {
            return None;
        }

        tenancy.open += 1;

        Some(Leaving {
            ends: ends_of_the_kept.clone(),
            end: None,
        })
    });

    house.open(Newcomer {
        said,
        token: std::env::var("XDG_ACTIVATION_TOKEN").ok(),
        wire: Some(wire),
        ..Newcomer::default()
    });

    if let Some(alone) = alone {
        let house = house.clone();

        alone.hears(move |AskedAgain { said, token }| {
            house.open(Newcomer {
                said,
                token,
                ..Newcomer::default()
            })
        });
    }

    loop {
        let end = ended.recv().map_err(|_| Error::NoScreen)?;
        let mut tenancy = tenancy.lock();

        tenancy.open -= 1;

        if tenancy.open == 0 {
            tenancy.is_closed = true;
            return end;
        }

        if let Err(error) = end {
            eprintln!("{}: {error}", own_name());
        }
    }
}

fn shown<A: App>(house: &House, newcomer: Newcomer, made: &impl Fn(Arrival) -> A) -> Result<()> {
    let Newcomer {
        travelling,
        said,
        token,
        hung,
        size,
        wire,
        from,
    } = newcomer;
    let settings = Settings::load().unwrap_or_default();
    let ready = wire
        .map_or_else(reached, Ok)
        .and_then(|wire| Ready::over(wire, settings));

    let ready = match (ready, travelling, from) {
        (Ok(ready), Some(travelling), _) => {
            let Travelling { parcel, views, .. } = *travelling;
            let app = made(Arrival::Moved(parcel));

            return ready.show_lodged(app, house, (token, hung), (size, Some(views)));
        }

        (Err(error), Some(travelling), Some(from)) => {
            let back = Knock::Arrives {
                travelling,
                place: usize::MAX,
                left: None,
            };

            if house.knocks_on(from, back).is_err() {
                eprintln!(
                    "{}: the tab of a window that was closed is lost",
                    own_name()
                );
            }

            return Err(error);
        }

        (ready, _, _) => ready?,
    };

    ready.show_lodged(
        made(Arrival::Asked(said)),
        house,
        (token, hung),
        (size, None),
    )
}
