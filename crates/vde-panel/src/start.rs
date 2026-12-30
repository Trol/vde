use std::{env, rc::Rc};

use vde_connections::heading;
use vde_programs::{Entry as Program, Group, Used};
use vde_status::Leaving;
use vde_toolkit::{
    BarButton, Cell, Drawn, Element, End, Item, Leads, Leaf, Many, Menus, Plate, Railed, Setting,
    Tone, Typing,
    config::{Arranged, Page, Settings},
    widgets::{Entry, Icon, Ink, mixed},
};
use vde_words::common;

use crate::{
    Message,
    faces::Known,
    files::{OwnFile, Seeker, words_of},
    words,
};

pub const NAME: &str = "start";

const ASIDE: f32 = 12.0;
const ROW: f32 = 34.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    LogOut,
    Machine(Leaving),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Pinned,
    All,
    Of(Group),
}

#[derive(Clone, Debug)]
pub enum Asked {
    Typed(String),
    Shown(Pane),
    Power(bool),
    First,
    End(Option<Ending>),
    CanEnd(Vec<Leaving>),
    Found(Vec<OwnFile>),
}

#[derive(Debug, Default)]
pub struct Start {
    programs: Rc<Vec<Known>>,
    used: Used,
    typed: String,
    pane: Option<Pane>,
    narrowed: Option<Group>,
    files: Vec<OwnFile>,
    seeker: Seeker,
    ends: Vec<Leaving>,
    ending: Option<Ending>,
    shows_power: bool,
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

    fn name(self) -> &'static str {
        match self {
            Self::LogOut => common::log_out(),
            Self::Machine(Leaving::Sleep) => common::sleep(),
            Self::Machine(Leaving::Restart) => common::restart(),
            Self::Machine(Leaving::TurnOff) => common::turn_off(),
        }
    }

    fn question(self) -> &'static str {
        match self {
            Self::LogOut => words::close_and_log_out(),
            Self::Machine(Leaving::Sleep) => words::put_to_sleep(),
            Self::Machine(Leaving::Restart) => words::close_and_restart(),
            Self::Machine(Leaving::TurnOff) => words::close_and_turn_off(),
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
        self.pane = None;
        self.narrowed = None;
        self.files.clear();
        self.seeker.stop();
        self.ending = None;
        self.shows_power = false;
    }

    pub fn take(&mut self, asked: Asked) {
        match asked {
            Asked::Typed(typed) => {
                self.typed = typed;
                self.narrowed = None;
                self.shows_power = false;
            }

            Asked::Shown(pane) => {
                self.shows_power = false;

                match pane {
                    Pane::Of(group) if self.is_searching() => {
                        self.narrowed = (self.narrowed != Some(group)).then_some(group);
                    }

                    pane => {
                        self.typed.clear();
                        self.narrowed = None;
                        self.files.clear();
                        self.seeker.stop();
                        self.pane = Some(pane);
                    }
                }
            }

            Asked::Power(shows_power) => self.shows_power = shows_power,

            Asked::End(ending) => {
                self.ending = ending;
                self.shows_power = false;
            }

            Asked::CanEnd(ends) => self.ends = ends,
            Asked::Found(files) => self.files = files,
            Asked::First => {}
        }
    }

    pub fn seek(&self, told: impl FnOnce(Vec<OwnFile>) + Send + 'static) {
        self.seeker.seek(self.typed.clone(), told);
    }

    pub fn first(&self) -> Option<Message> {
        let program = self
            .found_programs()
            .first()
            .and_then(|place| self.programs[*place].entry.clone())
            .map(|entry| Message::Begin(Box::new(entry)));

        program
            .or_else(|| {
                let page = *self.found_pages().first()?;

                Some(Message::OpenTheSettings(page.name()))
            })
            .or_else(|| {
                let file = self.found_files().first().copied()?;

                Some(Message::OpenTheFile(file.path.clone()))
            })
    }

    pub fn leaf(&self, settings: &Settings, today: String) -> Leaf<Message> {
        let (wide, tallest) = settings.start.size();

        Leaf {
            view: Element::railed(Railed {
                rail: self.rail(settings),
                body: self.body(settings, today),
                rising: self.shows_power.then(|| self.power()),
            }),
            wide: wide as f32,
            tallest: tallest as f32,
        }
    }

    fn is_searching(&self) -> bool {
        !self.typed.trim().is_empty()
    }

    fn pane(&self, settings: &Settings) -> Pane {
        let usual = || {
            if self.pinned(settings).is_empty() && self.most_used(settings).is_empty() {
                Pane::All
            } else {
                Pane::Pinned
            }
        };

        match self.pane {
            Some(Pane::Of(group)) if self.of_the_group(group).is_empty() => Pane::All,
            Some(pane) => pane,
            None => usual(),
        }
    }

    fn placed<'a>(&self, ids: impl Iterator<Item = &'a str>) -> Vec<usize> {
        ids.filter_map(|id| {
            self.programs
                .iter()
                .position(|known| known.entry.as_ref().is_some_and(|entry| entry.id == id))
        })
        .collect()
    }

    fn pinned(&self, settings: &Settings) -> Vec<usize> {
        self.placed(settings.start.pinned.iter().map(String::as_str))
    }

    fn most_used(&self, settings: &Settings) -> Vec<usize> {
        let most = self.used.most(settings.start.most_used as usize);

        self.placed(most.into_iter())
    }

    fn of_the_group(&self, group: Group) -> Vec<usize> {
        (0..self.programs.len())
            .filter(|place| self.group_of(*place) == Some(group))
            .collect()
    }

    fn group_of(&self, place: usize) -> Option<Group> {
        self.programs[place].entry.as_ref().map(|entry| entry.group)
    }

    fn own(&self, id: &str) -> Option<&Program> {
        self.programs
            .iter()
            .filter_map(|known| known.entry.as_ref())
            .find(|entry| entry.id == id)
    }

    fn sought(&self) -> Vec<usize> {
        let words = words_of(&self.typed);
        let mut found: Vec<(u32, f64, usize)> = self
            .programs
            .iter()
            .enumerate()
            .filter_map(|(place, known)| {
                let entry = known.entry.as_ref()?;

                Some((
                    away_from((&entry.name, &entry.about, &entry.id), &words)?,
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

    fn found_programs(&self) -> Vec<usize> {
        let mut found = self.sought();

        found.retain(|place| self.narrowed.is_none() || self.group_of(*place) == self.narrowed);
        found
    }

    fn found_pages(&self) -> Vec<Page> {
        const MOST: usize = 4;

        if !self.is_searching() || self.narrowed.is_some() {
            return Vec::new();
        }

        let words = words_of(&self.typed);
        let mut found: Vec<(u32, Page)> = Page::all()
            .filter_map(|page| Some((away_from((page.name(), page.about(), ""), &words)?, page)))
            .collect();

        found.sort_by_key(|(away, _)| *away);
        found.into_iter().take(MOST).map(|(_, page)| page).collect()
    }

    fn found_files(&self) -> Vec<&OwnFile> {
        if !self.is_searching() || self.narrowed.is_some() {
            return Vec::new();
        }

        let words = words_of(&self.typed);

        self.files
            .iter()
            .filter(|file| file.is_called(&words))
            .collect()
    }

    fn rail(&self, settings: &Settings) -> Element<Message> {
        const ABOVE_AND_BELOW: f32 = 10.0;

        let is_searching = self.is_searching();
        let shown = self.pane(settings);
        let lit: Vec<Group> = if is_searching {
            self.sought()
                .into_iter()
                .filter_map(|place| self.group_of(place))
                .collect()
        } else {
            Vec::new()
        };

        let pane = |icon, name: &str, pane: Pane, is_lit: bool| {
            let is_chosen = match pane {
                Pane::Of(group) if is_searching => self.narrowed == Some(group),
                _ => !is_searching && shown == pane,
            };
            let means = is_lit.then_some(Message::Start(Asked::Shown(pane)));

            rail_button(icon, name, is_chosen, means)
        };

        let top = vec![
            pane(Icon::Pin, words::pinned(), Pane::Pinned, true),
            pane(Icon::Start, words::all_programs(), Pane::All, true),
        ];
        let kinds: Vec<Element<Message>> = Group::ALL
            .into_iter()
            .filter(|group| settings.start.shows_kinds && !self.of_the_group(*group).is_empty())
            .map(|group| {
                let is_lit = !is_searching || lit.contains(&group);

                pane(sign_of(group), group.name(), Pane::Of(group), is_lit)
            })
            .collect();

        let begun = |icon, name: &str, id: &str| {
            let entry = self.own(id)?.clone();
            let means = Message::Begin(Box::new(entry));

            Some(rail_button(icon, name, false, Some(means)))
        };
        let power = rail_button(
            Icon::Power,
            words::power(),
            self.shows_power,
            Some(Message::Start(Asked::Power(!self.shows_power))),
        );

        let bottom = begun(Icon::Folder, common::files(), "vde-files")
            .into_iter()
            .chain(begun(Icon::Settings, common::settings(), "vde-settings"))
            .chain([power])
            .collect();

        let parting = (!kinds.is_empty())
            .then(|| Element::around(ASIDE, 0.0, Element::Parting))
            .into_iter();

        Element::stacked(
            std::iter::once(Element::around(ASIDE, ABOVE_AND_BELOW, Element::close(top)))
                .chain(parting)
                .chain([
                    Element::scrolled("rail", Element::around(ASIDE, 0.0, Element::close(kinds))),
                    Element::around(ASIDE, ABOVE_AND_BELOW, Element::close(bottom)),
                ])
                .collect(),
        )
    }

    fn body(&self, settings: &Settings, today: String) -> Element<Message> {
        const ABOVE_AND_BELOW_THE_FOOT: f32 = 6.0;

        let search = Element::Typing(Typing {
            key: "start".to_owned(),
            text: self.typed.clone(),
            unless_typed: words::type_to_search().to_owned(),
            icon: Some(Icon::Search),
            takes_the_keys: true,
            is_wide: true,
            selects: None,
            typed: Rc::new(|typed| Message::Start(Asked::Typed(typed))),
            entered: Some(Message::Start(Asked::First)),
        });
        let content = if self.is_searching() {
            self.found(settings)
        } else {
            match self.pane(settings) {
                Pane::Pinned => self.kept(settings),
                Pane::All => self.all(settings),
                Pane::Of(group) => self.kind(group, settings),
            }
        };

        Element::stacked(vec![
            Element::around(ASIDE, ASIDE, search),
            content,
            Element::Parting,
            Element::around(ASIDE, ABOVE_AND_BELOW_THE_FOOT, self.foot(settings, today)),
        ])
    }

    fn kept(&self, settings: &Settings) -> Element<Message> {
        let (pinned, most) = (self.pinned(settings), self.most_used(settings));

        let title = if pinned.is_empty() && !most.is_empty() {
            words::used_most()
        } else {
            words::pinned()
        };
        let mut parts = Vec::new();

        if pinned.is_empty() && most.is_empty() {
            parts.push(Element::toned(words::right_click_to_keep(), Tone::Faint));
        }

        if !pinned.is_empty() {
            parts.push(self.arranged(pinned, settings));

            if !most.is_empty() {
                parts.push(heading(words::used_most()));
            }
        }

        if !most.is_empty() {
            let rows = most
                .into_iter()
                .map(|place| item(&self.programs[place], settings))
                .collect();

            parts.push(Element::column(rows));
        }

        Element::stacked(vec![
            titled(title, String::new(), settings),
            scrolled("pinned", parts),
        ])
    }

    fn all(&self, settings: &Settings) -> Element<Message> {
        let places: Vec<usize> = (0..self.programs.len()).collect();
        let count = places.len().to_string();

        let programs = match settings.start.arranged {
            Arranged::Grid => self.arranged(places, settings),
            Arranged::List => self.lettered(places, settings),
        };

        Element::stacked(vec![
            titled(words::all_programs(), count, settings),
            scrolled("all", vec![programs]),
        ])
    }

    fn kind(&self, group: Group, settings: &Settings) -> Element<Message> {
        let places = self.of_the_group(group);
        let count = words::program_count(places.len());

        let programs = match settings.start.arranged {
            Arranged::Grid => self.arranged(places, settings),
            Arranged::List => Element::column(
                places
                    .into_iter()
                    .map(|place| plate(&self.programs[place], false, End::Nothing, settings))
                    .collect(),
            ),
        };

        Element::stacked(vec![
            titled(group.name(), count, settings),
            scrolled(&format!("kind {group:?}"), vec![programs]),
        ])
    }

    fn found(&self, settings: &Settings) -> Element<Message> {
        let programs = self.found_programs();
        let (pages, files) = (self.found_pages(), self.found_files());
        let title = Element::around(ASIDE, 0.0, Element::heading(words::results()));
        let key = format!("found {} {:?}", self.typed, self.narrowed);

        if programs.is_empty() && pages.is_empty() && files.is_empty() {
            let nothing = Element::toned(words::nothing_called_that(), Tone::Faint);

            return Element::stacked(vec![title, scrolled(&key, vec![nothing])]);
        }

        let mut is_first = programs.is_empty();

        let mut first = || std::mem::take(&mut is_first);
        let mut parts = Vec::new();

        if !programs.is_empty() {
            let plates = programs
                .into_iter()
                .enumerate()
                .map(|(order, place)| {
                    let group = self.group_of(place).unwrap_or_default();
                    let end = End::Told(group.name().to_owned());

                    plate(&self.programs[place], order == 0, end, settings)
                })
                .collect();

            parts.push(Element::column(plates));
        }

        if !pages.is_empty() || !files.is_empty() {
            let pages = pages.into_iter().map(|page| {
                let means = Message::OpenTheSettings(page.name());

                told_of(
                    Icon::Settings,
                    page.name(),
                    common::settings(),
                    first(),
                    means,
                )
            });
            let mut others: Vec<Element<Message>> = pages.collect();

            others.extend(files.into_iter().map(|file| {
                let means = Message::OpenTheFile(file.path.clone());

                told_of(Icon::File, &file.name, &file.place, first(), means)
            }));
            parts.push(heading(words::settings_and_files()));
            parts.push(Element::column(others));
        }

        Element::stacked(vec![title, scrolled(&key, parts)])
    }

    fn arranged(&self, places: Vec<usize>, settings: &Settings) -> Element<Message> {
        const WIDE: f32 = 96.0;
        const SIDE: f32 = 40.0;
        const AROUND: f32 = 22.0;
        const TWO_LINES: f32 = 40.0;

        let share = settings.text.share() as f32;
        let programs = Rc::clone(&self.programs);
        let settings = Rc::new(settings.clone());

        Element::Many(match settings.start.arranged {
            Arranged::Grid => Many {
                is_a_table: false,
                count: places.len(),
                wide: Some(WIDE),
                tall: SIDE + AROUND + TWO_LINES * share,
                made: Rc::new(move |at| cell(&programs[places[at]], SIDE, &settings)),
                picks: None,
            },
            Arranged::List => Many {
                is_a_table: false,
                count: places.len(),
                wide: None,
                tall: ROW * share.max(1.0),
                made: Rc::new(move |at| item(&programs[places[at]], &settings)),
                picks: None,
            },
        })
    }

    fn lettered(&self, places: Vec<usize>, settings: &Settings) -> Element<Message> {
        let share = settings.text.share() as f32;
        let programs = Rc::clone(&self.programs);
        let settings = Rc::new(settings.clone());

        Element::Many(Many {
            is_a_table: false,
            count: places.len(),
            wide: None,
            tall: ROW * share.max(1.0),
            made: Rc::new(move |at| {
                let letter = |at: usize| programs[places[at]].name().map(initial);
                let is_new = at == 0 || letter(at - 1) != letter(at);

                let margin = margin(letter(at).filter(|_| is_new));

                Element::row(vec![margin, item(&programs[places[at]], &settings)])
            }),
            picks: None,
        })
    }

    fn power(&self) -> Element<Message> {
        let ending = |ending: Ending| {
            let means = Message::Start(Asked::End(Some(ending)));

            choice(ending.icon(), ending.name(), means)
        };
        let mut all = vec![
            choice(Icon::Lock, common::lock(), Message::Lock),
            ending(Ending::LogOut),
        ];

        if !self.ends.is_empty() {
            all.push(Element::Parting);
            all.extend(self.ends.iter().copied().map(Ending::Machine).map(ending));
        }

        Element::close(all)
    }

    fn foot(&self, settings: &Settings, today: String) -> Element<Message> {
        const NARROW: u32 = 480;

        if let Some(ending) = self.ending {
            let question = Element::text(ending.question());
            let answers = [
                Element::Spread,
                Element::button(words::no(), Message::Start(Asked::End(None))),
                Element::main_button(ending.name(), Message::End(ending)),
            ];

            return if settings.start.size().0 < NARROW {
                Element::column(vec![question, Element::row(answers.into())])
            } else {
                Element::row(std::iter::once(question).chain(answers).collect())
            };
        }

        let person = env::var("USER").unwrap_or_default();

        Element::row(vec![
            avatar(initial(&person)),
            Element::heading(person),
            Element::Spread,
            Element::toned(today, Tone::Faint),
            Element::icon(Icon::Lock, Some(Message::Lock)).told(common::lock()),
        ])
    }
}

fn initial(name: &str) -> char {
    name.chars()
        .next()
        .filter(|letter| letter.is_alphabetic())
        .map_or('#', |letter| letter.to_uppercase().next().unwrap_or(letter))
}

fn margin(letter: Option<char>) -> Element<Message> {
    const WIDE: f32 = 18.0;

    let letter = letter.map(String::from).unwrap_or_default();

    Element::Drawn(Drawn {
        wide: Some(WIDE),
        tall: WIDE,
        draw: Rc::new(move |within, on| {
            let ink = Ink::of(on.wear.accent_ink, on.wear.ground).bold_if(true);

            on.middle(within, &letter, ink);
        }),
    })
}

fn avatar(letter: char) -> Element<Message> {
    const SIDE: f32 = 28.0;
    const TINTED: f32 = 0.2;

    let letter = String::from(letter);

    Element::Drawn(Drawn {
        wide: Some(SIDE),
        tall: SIDE,
        draw: Rc::new(move |within, on| {
            let side = on.of(SIDE);
            let circle = within.centered(side, side);
            let ground = mixed(on.wear.ground, on.wear.accent, TINTED);
            let ink = Ink::of(on.wear.accent_ink, ground).bold_if(true);

            on.fill(circle, ground, side / 2.0);
            on.middle(circle, &letter, ink);
        }),
    })
}

fn rail_button(
    icon: Icon,
    name: &str,
    is_chosen: bool,
    means: Option<Message>,
) -> Element<Message> {
    Element::BarButton(BarButton {
        icon: Some(icon),
        swatch: None,
        text: String::new(),
        is_chosen,
        is_main: false,
        is_small: true,
        leads: Leads::Nowhere,
        means,
        menu: None,
    })
    .told(name)
}

fn titled(name: &str, note: String, settings: &Settings) -> Element<Message> {
    let arranged = [(Icon::Grid, Arranged::Grid), (Icon::Rows, Arranged::List)];
    let switch = Element::setting(
        "",
        "",
        Setting::Icons {
            chosen: arranged
                .iter()
                .position(|(_, one)| *one == settings.start.arranged),
            options: arranged
                .into_iter()
                .map(|(icon, one)| (icon, Message::Arrange(one)))
                .collect(),
        },
        None,
    );

    Element::around(
        ASIDE,
        0.0,
        Element::row(vec![
            Element::heading(name),
            Element::toned(note, Tone::Faint),
            Element::Spread,
            switch,
        ]),
    )
}

fn scrolled(key: &str, parts: Vec<Element<Message>>) -> Element<Message> {
    const ABOVE_AND_BELOW: f32 = 4.0;

    let parts = Element::around(ASIDE, ABOVE_AND_BELOW, Element::column(parts));

    Element::scrolled(key, parts)
}

fn choice(icon: Icon, text: &str, means: Message) -> Element<Message> {
    Element::Entry(entry(icon, text, means))
}

fn entry(icon: Icon, text: &str, means: Message) -> Entry<Message> {
    Entry {
        means,
        icon,
        text: text.to_owned(),
        about: String::new(),
        chords: Vec::new(),
        marked: None,
    }
}

fn told_of(
    icon: Icon,
    text: &str,
    about: &str,
    is_chosen: bool,
    means: Message,
) -> Element<Message> {
    Element::Item(Item {
        icon: Some(icon),
        picture: None,
        text: text.to_owned(),
        tone: Tone::Plain,
        about: about.to_owned(),
        is_chosen,
        means: Some(means),
        menu: None,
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
    .about_beside()
}

fn plate(
    known: &Known,
    is_chosen: bool,
    end: End<Message>,
    settings: &Settings,
) -> Element<Message> {
    let Some(entry) = &known.entry else {
        return Element::Spread;
    };

    Element::Plate(Plate {
        picture: known.picture.clone(),
        about: entry.about.clone(),
        end,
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
        let checked = |is_so| if is_so { Icon::Check } else { Icon::Blank };
        let open = vec![entry(
            Icon::Open,
            common::open(),
            Message::Begin(Box::new(program.clone())),
        )];
        let actions = program
            .actions
            .iter()
            .map(|action| {
                let done = Box::new(program.doing(action));

                entry(Icon::Plus, &action.name, Message::Begin(done))
            })
            .collect();
        let kept = vec![
            entry(
                checked(in_the_menu),
                words::keep_at_top(),
                Message::PinToTheMenu(program.id.clone(), !in_the_menu),
            ),
            entry(
                checked(on_the_panel),
                words::keep_on_panel(),
                Message::Pin(program.id.clone(), !on_the_panel),
            ),
        ];

        [open, actions, kept]
            .into_iter()
            .filter(|entries: &Vec<_>| !entries.is_empty())
            .collect()
    })
}

fn away_from((name, about, id): (&str, &str, &str), words: &[String]) -> Option<u32> {
    let name = name.to_lowercase();
    let about = about.to_lowercase();
    let id = id.to_lowercase();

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
    use vde_programs::{Action, Entry, Group, Kind};
    use vde_status::Leaving;
    use vde_toolkit::{config::Settings, widgets::Icon};

    use super::{Asked, Ending, Pane, Start, menu_of};
    use crate::{Message, faces::Known, files::OwnFile};

    fn entry(name: &str, about: &str, group: Group) -> Entry {
        Entry {
            id: name.to_lowercase(),
            name: name.to_owned(),
            about: about.to_owned(),
            kind: Kind::Other,
            group,
            icon: None,
            window: None,
            command: name.to_lowercase(),
            folder: None,
            needs: None,
            is_in_a_terminal: false,
            opens: Vec::new(),
            actions: Vec::new(),
        }
    }

    fn start_with(programs: &[(&str, &str, Group)]) -> Start {
        let mut start = Start::default();

        start.learn(
            programs
                .iter()
                .map(|(name, about, group)| Known {
                    entry: Some(entry(name, about, *group)),
                    picture: None,
                })
                .collect(),
        );
        start
    }

    fn names(start: &Start, places: Vec<usize>) -> Vec<&str> {
        places
            .into_iter()
            .filter_map(|place| start.programs[place].name())
            .collect()
    }

    fn typed(start: &mut Start, text: &str) {
        start.take(Asked::Typed(text.to_owned()));
    }

    fn file(name: &str) -> OwnFile {
        OwnFile {
            name: name.to_owned(),
            place: "Documents".to_owned(),
            path: format!("/home/alex/Documents/{name}").into(),
        }
    }

    #[test]
    fn programs_are_found_by_name_first_and_then_by_what_they_are() {
        let mut start = start_with(&[
            ("Web Browser", "Reads pages", Group::Internet),
            ("Files", "Browses folders", Group::System),
            ("Brow", "", Group::Other),
            ("Notes", "Writes text", Group::Tools),
        ]);

        typed(&mut start, "brow");

        assert_eq!(
            names(&start, start.found_programs()),
            ["Brow", "Web Browser", "Files"]
        );
        assert!(matches!(start.first(), Some(Message::Begin(program)) if program.name == "Brow"));

        typed(&mut start, "browser notes");

        assert!(start.first().is_none());
    }

    #[test]
    fn it_opens_on_what_is_pinned_and_else_on_all_programs() {
        let mut start = start_with(&[("Notes", "", Group::Tools)]);
        let mut settings = Settings::default();

        assert_eq!(start.pane(&settings), Pane::All);

        settings.start.pinned = vec!["notes".to_owned()];

        assert_eq!(start.pane(&settings), Pane::Pinned);

        start.take(Asked::Shown(Pane::Of(Group::Tools)));

        assert_eq!(start.pane(&settings), Pane::Of(Group::Tools));

        start.take(Asked::Shown(Pane::Of(Group::Games)));

        assert_eq!(start.pane(&settings), Pane::All);
    }

    #[test]
    fn a_kind_narrows_what_is_sought_and_another_page_ends_the_search() {
        let mut start = start_with(&[
            ("Filelight", "", Group::System),
            ("Firefox", "", Group::Internet),
        ]);

        typed(&mut start, "fi");
        start.take(Asked::Found(vec![file("field notes.md")]));
        start.take(Asked::Shown(Pane::Of(Group::Internet)));

        assert_eq!(names(&start, start.found_programs()), ["Firefox"]);
        assert!(start.found_files().is_empty());
        assert!(start.found_pages().is_empty());

        start.take(Asked::Shown(Pane::Of(Group::Internet)));

        assert_eq!(start.found_programs().len(), 2);
        assert_eq!(start.found_files().len(), 1);

        start.take(Asked::Shown(Pane::All));

        assert!(!start.is_searching());
    }

    #[test]
    fn enter_opens_a_settings_page_or_a_file_where_no_program_is_called_so() {
        let mut start = start_with(&[("Notes", "", Group::Tools)]);

        typed(&mut start, "bluetooth");

        assert!(matches!(
            start.first(),
            Some(Message::OpenTheSettings("Bluetooth"))
        ));

        typed(&mut start, "firewood");
        start.take(Asked::Found(vec![file("firewood.ods")]));

        assert!(matches!(
            start.first(),
            Some(Message::OpenTheFile(path)) if path.ends_with("firewood.ods")
        ));

        typed(&mut start, "firewood list");

        assert!(start.first().is_none());
    }

    #[test]
    fn a_right_click_offers_what_else_the_program_does_and_checks_where_it_is_kept() {
        let mut browser = entry("Browser", "", Group::Internet);
        let mut settings = Settings::default();

        browser.actions = vec![Action {
            name: "New window".to_owned(),
            command: "browser --new-window".to_owned(),
        }];
        settings.start.pinned = vec!["browser".to_owned()];

        let menu = menu_of(&browser, &settings)();
        let said: Vec<Vec<(Icon, &str)>> = menu
            .iter()
            .map(|group| {
                group
                    .iter()
                    .map(|entry| (entry.icon, entry.text.as_str()))
                    .collect()
            })
            .collect();

        assert_eq!(
            said,
            [
                vec![(Icon::Open, "Open")],
                vec![(Icon::Plus, "New window")],
                vec![
                    (Icon::Check, "Keep at the top"),
                    (Icon::Blank, "Keep on the panel"),
                ],
            ]
        );
        assert!(matches!(
            &menu[1][0].means,
            Message::Begin(program) if program.command == "browser --new-window"
        ));
    }

    #[test]
    fn a_question_puts_the_power_choices_away_and_is_gone_when_the_menu_opens_anew() {
        let mut start = Start::default();

        start.take(Asked::Power(true));
        start.take(Asked::End(Some(Ending::Machine(Leaving::Restart))));

        assert!(!start.shows_power);
        assert_eq!(start.ending, Some(Ending::Machine(Leaving::Restart)));

        start.begin();

        assert_eq!(start.ending, None);
    }
}
