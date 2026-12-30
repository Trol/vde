use std::{env, rc::Rc};

use vde_connections::heading;
use vde_programs::{Entry as Program, Group, Used};
use vde_status::Leaving;
use vde_toolkit::{
    Cell, Drawn, Element, End, Item, Leaf, Many, Menus, Plate, Spot, Tone, Typing,
    config::{Arranged, Settings},
    widgets::{Entry, Icon},
};

use crate::{Message, faces::Known};

pub const NAME: &str = "start";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    LogOut,
    Machine(Leaving),
}

#[derive(Clone, Debug)]
pub enum Asked {
    Typed(String),
    Shown(Option<Group>),
    First,
    End(Option<Ending>),
    CanEnd(Vec<Leaving>),
}

#[derive(Debug, Default)]
pub struct Start {
    programs: Rc<Vec<Known>>,
    used: Used,
    typed: String,
    group: Option<Group>,
    ends: Vec<Leaving>,
    ending: Option<Ending>,
}

impl Ending {
    const fn icon(self) -> Icon {
        match self {
            Self::LogOut => Icon::Open,
            Self::Machine(Leaving::Sleep) => Icon::Moon,
            Self::Machine(Leaving::Restart) => Icon::Restart,
            Self::Machine(Leaving::TurnOff) => Icon::Power,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::LogOut => "Log out",
            Self::Machine(Leaving::Sleep) => "Sleep",
            Self::Machine(Leaving::Restart) => "Restart",
            Self::Machine(Leaving::TurnOff) => "Turn off",
        }
    }

    const fn question(self) -> &'static str {
        match self {
            Self::LogOut => "Close every program and log out?",
            Self::Machine(Leaving::Sleep) => "Put this computer to sleep?",
            Self::Machine(Leaving::Restart) => "Close every program and restart?",
            Self::Machine(Leaving::TurnOff) => "Close every program and turn off?",
        }
    }
}

impl Start {
    pub fn learn(&mut self, programs: Vec<Known>) {
        self.programs = Rc::new(programs);
    }

    pub fn begin(&mut self) {
        self.used = Used::load();
        self.typed.clear();
        self.group = None;
        self.ending = None;
    }

    pub fn take(&mut self, asked: Asked) {
        match asked {
            Asked::Typed(typed) => self.typed = typed,
            Asked::Shown(group) => self.group = group,
            Asked::End(ending) => self.ending = ending,
            Asked::CanEnd(ends) => self.ends = ends,
            Asked::First => {}
        }
    }

    pub fn first(&self) -> Option<Program> {
        self.sought()
            .first()
            .and_then(|place| self.programs[*place].entry.clone())
    }

    pub fn leaf(&self, settings: &Settings) -> Leaf<Message> {
        let (wide, tallest) = settings.start.size();
        let search = Element::Typing(Typing {
            key: "start".to_owned(),
            text: self.typed.clone(),
            unless_typed: "Type to search programs".to_owned(),
            icon: Some(Icon::Search),
            takes_the_keys: true,
            is_wide: true,
            is_secret: false,
            selects: None,
            typed: Rc::new(|typed| Message::Start(Asked::Typed(typed))),
            entered: Some(Message::Start(Asked::First)),
        });
        let programs = if self.typed.trim().is_empty() {
            self.all(settings)
        } else {
            self.found(settings)
        };

        Leaf {
            view: Element::column(vec![search, programs, Element::Rule, self.foot()]),
            wide: wide as f32,
            tallest: tallest as f32,
        }
    }

    fn all(&self, settings: &Settings) -> Element<Message> {
        let start = &settings.start;
        let placed = |ids: &mut dyn Iterator<Item = &str>| -> Vec<usize> {
            ids.filter_map(|id| {
                self.programs
                    .iter()
                    .position(|known| known.entry.as_ref().is_some_and(|entry| entry.id == id))
            })
            .collect()
        };
        let mut parts = Vec::new();

        if self.group.is_none() {
            let pinned = placed(&mut start.pinned.iter().map(String::as_str));
            let most: Vec<&str> = self.used.most(start.most_used as usize);
            let most = placed(&mut most.into_iter());

            for (name, places) in [("Pinned", pinned), ("Used most", most)] {
                if !places.is_empty() {
                    parts.push(heading(name));
                    parts.push(self.arranged(places, settings));
                }
            }

            if !parts.is_empty() {
                parts.push(heading("All programs"));
            }
        }

        let of_the_group = (0..self.programs.len())
            .filter(|place| {
                self.group.is_none()
                    || self.programs[*place]
                        .entry
                        .as_ref()
                        .map(|entry| entry.group)
                        == self.group
            })
            .collect();

        parts.push(self.arranged(of_the_group, settings));

        let key = format!("programs {:?}", self.group);
        let programs = Element::scrolled(key, Element::column(parts));

        if start.shows_kinds {
            Element::row(vec![self.groups(), Element::Fence(1.0), programs])
        } else {
            programs
        }
    }

    fn found(&self, settings: &Settings) -> Element<Message> {
        let found = self.sought();

        if found.is_empty() {
            return Element::scrolled(
                "nothing",
                Element::toned("No program is called that", Tone::Faint),
            );
        }

        let items = found
            .into_iter()
            .enumerate()
            .map(|(order, place)| plate(&self.programs[place], order == 0, settings))
            .collect();

        Element::scrolled(format!("found {}", self.typed), Element::column(items))
    }

    fn sought(&self) -> Vec<usize> {
        let words: Vec<String> = self
            .typed
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let mut found: Vec<(u32, f64, usize)> = self
            .programs
            .iter()
            .enumerate()
            .filter_map(|(place, known)| {
                let entry = known.entry.as_ref()?;

                Some((
                    away_from(entry, &words)?,
                    -self.used.weight_of(&entry.id),
                    place,
                ))
            })
            .collect();

        found.sort_by(|one, other| {
            one.0
                .cmp(&other.0)
                .then(one.1.total_cmp(&other.1))
                .then(one.2.cmp(&other.2))
        });
        found.into_iter().map(|(_, _, place)| place).collect()
    }

    fn groups(&self) -> Element<Message> {
        const WIDE: f32 = 176.0;

        let is_there = |group: &Group| {
            self.programs
                .iter()
                .filter_map(|known| known.entry.as_ref())
                .any(|entry| entry.group == *group)
        };
        let spot = |icon, name: &str, group: Option<Group>| {
            Element::Spot(Spot {
                is_chosen: self.group == group,
                ..Spot::of(icon, name, Message::Start(Asked::Shown(group)))
            })
        };

        let groups = Group::ALL
            .into_iter()
            .filter(is_there)
            .map(|group| spot(sign_of(group), group.name(), Some(group)));

        Element::at_most(
            WIDE,
            Element::scrolled(
                "groups",
                Element::column(
                    std::iter::once(spot(Icon::Start, "All programs", None))
                        .chain(groups)
                        .collect(),
                ),
            ),
        )
    }

    fn arranged(&self, places: Vec<usize>, settings: &Settings) -> Element<Message> {
        const WIDE: f32 = 88.0;
        const SIDE: f32 = 40.0;
        const AROUND: f32 = 22.0;
        const TWO_LINES: f32 = 40.0;
        const ROW: f32 = 34.0;

        let share = settings.text.share() as f32;
        let programs = Rc::clone(&self.programs);
        let settings = Rc::new(settings.clone());

        Element::Many(match settings.start.arranged {
            Arranged::Grid => Many {
                is_ruled: false,
                count: places.len(),
                wide: Some(WIDE),
                tall: SIDE + AROUND + TWO_LINES * share,
                made: Rc::new(move |at| cell(&programs[places[at]], SIDE, &settings)),
                picks: None,
            },
            Arranged::List => Many {
                is_ruled: false,
                count: places.len(),
                wide: None,
                tall: ROW * share.max(1.0),
                made: Rc::new(move |at| item(&programs[places[at]], &settings)),
                picks: None,
            },
        })
    }

    fn foot(&self) -> Element<Message> {
        if let Some(ending) = self.ending {
            return Element::row(vec![
                Element::text(ending.question()),
                Element::Spread,
                Element::button("No", Message::Start(Asked::End(None))),
                Element::main_button(ending.name(), Message::End(ending)),
            ]);
        }

        let person = env::var("USER").unwrap_or_default();
        let settings = self
            .programs
            .iter()
            .filter_map(|known| known.entry.as_ref())
            .find(|entry| entry.id == "vde-settings")
            .map(|entry| {
                Element::icon(
                    Icon::Settings,
                    Some(Message::Begin(Box::new(entry.clone()))),
                )
                .told("Settings")
            });
        let ends = std::iter::once(Ending::LogOut)
            .chain(self.ends.iter().copied().map(Ending::Machine))
            .map(|ending| {
                Element::icon(
                    ending.icon(),
                    Some(Message::Start(Asked::End(Some(ending)))),
                )
                .told(ending.name())
            });

        Element::row(
            [
                sign(Icon::Person),
                Element::heading(person),
                Element::Spread,
            ]
            .into_iter()
            .chain(settings)
            .chain([Element::icon(Icon::Lock, Some(Message::Lock)).told("Lock")])
            .chain(ends)
            .collect(),
        )
    }
}

fn sign(icon: Icon) -> Element<Message> {
    const SIDE: f32 = 20.0;

    Element::Drawn(Drawn {
        wide: Some(SIDE),
        tall: SIDE,
        draw: Rc::new(move |within, on| {
            let (ink, ground) = (on.wear.text, on.wear.ground);

            on.icon_within(within, SIDE, icon, ink, ground);
        }),
    })
}

fn cell(known: &Known, side: f32, settings: &Settings) -> Element<Message> {
    let Some(entry) = &known.entry else {
        return Element::Spread;
    };

    Element::Cell(Cell {
        name: entry.name.clone(),
        icon: Icon::Window,
        picture: known.picture.clone(),
        side,
        tone: Tone::Plain,
        is_chosen: false,
        means: Some(Message::Begin(Box::new(entry.clone()))),
        menu: Some(menu_of(entry, settings)),
    })
}

fn item(known: &Known, settings: &Settings) -> Element<Message> {
    let Some(entry) = &known.entry else {
        return Element::Spread;
    };

    Element::Item(Item {
        icon: Some(Icon::Window),
        picture: known.picture.clone(),
        text: entry.name.clone(),
        tone: Tone::Plain,
        about: entry.about.clone(),
        is_chosen: false,
        means: Some(Message::Begin(Box::new(entry.clone()))),
        menu: Some(menu_of(entry, settings)),
    })
}

fn plate(known: &Known, is_chosen: bool, settings: &Settings) -> Element<Message> {
    let Some(entry) = &known.entry else {
        return Element::Spread;
    };

    Element::Plate(Plate {
        picture: known.picture.clone(),
        about: entry.about.clone(),
        end: End::Told(entry.group.name().to_owned()),
        is_chosen,
        means: Some(Message::Begin(Box::new(entry.clone()))),
        menu: Some(menu_of(entry, settings)),
        ..Plate::of(Icon::Window, &entry.name)
    })
}

const fn sign_of(group: Group) -> Icon {
    match group {
        Group::Internet => Icon::Globe,
        Group::Office => Icon::Page,
        Group::Pictures => Icon::Image,
        Group::Media => Icon::Music,
        Group::Games => Icon::Games,
        Group::Building => Icon::Code,
        Group::Learning => Icon::Font,
        Group::Tools => Icon::Sliders,
        Group::System => Icon::Settings,
        Group::Other => Icon::Window,
    }
}

fn menu_of(program: &Program, settings: &Settings) -> Menus<Message> {
    let is_in = |pinned: &[String]| pinned.contains(&program.id);
    let (in_the_menu, on_the_panel) =
        (is_in(&settings.start.pinned), is_in(&settings.panel.pinned));
    let program = program.clone();

    Rc::new(move || {
        let entry = |icon, text: &str, means| Entry {
            means,
            icon,
            text: text.to_owned(),
            about: String::new(),
            chords: Vec::new(),
            marked: None,
        };

        vec![
            vec![entry(
                Icon::Open,
                "Open",
                Message::Begin(Box::new(program.clone())),
            )],
            vec![
                entry(
                    Icon::Pin,
                    if in_the_menu {
                        "Take off the top"
                    } else {
                        "Keep at the top"
                    },
                    Message::PinToTheMenu(program.id.clone(), !in_the_menu),
                ),
                entry(
                    Icon::Pin,
                    if on_the_panel {
                        "Take off the panel"
                    } else {
                        "Keep on the panel"
                    },
                    Message::Pin(program.id.clone(), !on_the_panel),
                ),
            ],
        ]
    })
}

fn away_from(entry: &Program, words: &[String]) -> Option<u32> {
    let name = entry.name.to_lowercase();
    let about = entry.about.to_lowercase();
    let id = entry.id.to_lowercase();

    words
        .iter()
        .map(|word| {
            if name.starts_with(word) {
                Some(0)
            } else if name
                .split(|letter: char| !letter.is_alphanumeric())
                .any(|part| part.starts_with(word))
            {
                Some(1)
            } else if name.contains(word) {
                Some(2)
            } else if about.contains(word) || id.contains(word) {
                Some(4)
            } else {
                None
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use vde_programs::{Entry, Group, Kind};

    use super::{Asked, Start};
    use crate::faces::Known;

    fn known(name: &str, about: &str) -> Known {
        Known {
            entry: Some(Entry {
                id: name.to_lowercase(),
                name: name.to_owned(),
                about: about.to_owned(),
                kind: Kind::Other,
                group: Group::Other,
                icon: None,
                window: None,
                command: String::new(),
                folder: None,
                needs: None,
                is_in_a_terminal: false,
                opens: Vec::new(),
            }),
            picture: None,
        }
    }

    #[test]
    fn programs_are_found_by_name_first_and_then_by_what_they_are() {
        let mut start = Start::default();

        start.learn(vec![
            known("Web Browser", "Reads pages"),
            known("Files", "Browses folders"),
            known("Brow", ""),
            known("Notes", "Writes text"),
        ]);
        start.take(Asked::Typed("brow".to_owned()));

        let names: Vec<String> = start
            .sought()
            .into_iter()
            .filter_map(|place| Some(start.programs[place].entry.as_ref()?.name.clone()))
            .collect();

        assert_eq!(names, ["Brow", "Web Browser", "Files"]);
        assert_eq!(start.first().unwrap().name, "Brow");

        start.take(Asked::Typed("browser notes".to_owned()));

        assert_eq!(start.first(), None);
    }
}
