mod error;
mod faces;
mod keeping;
mod numbers;
mod pages;
mod sheet;

use std::{
    env,
    path::PathBuf,
    process::{Child, Command, ExitCode},
    rc::Rc,
    thread,
};

use vde_config::{
    ADMINISTRATORS_FILE, Administrator, Lock, Notifiers, Page, Screen, Settings, Trial, Watch,
};
use vde_connections::{bluetooth, network, sound};
use vde_core::{Chord, Picture, Size};
use vde_programs::Dress;
use vde_status::{Battery, Leaving, PowerProfiles, Profiles, has_a_lid};
use vde_theme::{Appearance, Theme};
use vde_toolkit::{
    Alone, App, Aside, AskedAgain, Desk, Element, Frame, Item, Leaf, Spot, Started, Stroke, Text,
    Tone, render::Fonts, widgets,
};
use vde_work::{Asked, Choosing, Chosen, Rule, Sort, answered_by};

use crate::{
    error::Result,
    faces::{Faces, Painted},
    pages::{
        about::About,
        accent,
        appearance::{self, Packs, Walls},
        beginning::{self, Beginning},
        connection_of,
        connections::{Connections, Heard},
        defaults::{self, Defaults},
        icon_of,
        keyboard::{self, Layout},
        picker::{self, Own},
        screens::{Known, Screens},
        sheet_of,
        shortcuts::{self, Shortcuts, Struck, Wanted},
    },
    sheet::{Body, Change, Group},
};

#[derive(Default)]
struct Choices {
    fonts: Vec<String>,
    fixed_fonts: Vec<String>,
    icon_themes: Vec<String>,
    pointer_themes: Vec<String>,
    layouts: Vec<Layout>,
}

#[derive(Default)]
pub struct SettingsApp {
    page: Page,
    sought: String,
    sought_in_the_leaf: String,
    beginning: Beginning,
    defaults: Defaults,
    about: About,
    notifiers: Notifiers,
    connections: Connections,
    settings: Settings,
    administrator: Administrator,
    choices: Choices,
    screens: Screens,
    own_colour: Own,
    walls: Walls,
    pub wallpaper_screen: Option<String>,
    packs: Packs,
    shortcuts: Shortcuts,
    profiles: Option<Profiles>,
    pub power_profiles: Option<PowerProfiles>,
    pub can_hibernate: bool,
    pub has_a_battery: bool,
    pub has_a_lid: bool,
    is_kept: bool,
    icon: Option<Picture>,
    big_icon: Option<Picture>,
    pub faces: Faces,
    alone: Option<Alone>,
    keeping: Option<Child>,
    numbers: Option<Child>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Turn(Page),
    Widen(Option<f32>),
    Seek(String),
    SeekInTheLeaf(String),
    Change(Change),
    Take(Change),
    OwnColour(picker::Part, Stroke),
    WriteAColour(String),
    PickAScreen(String),
    Stroke(Stroke),
    Screens(Vec<Known>),
    ShowTheNumbers,
    ChooseAWallpaper,
    ChooseAFolderForPictures,
    FolderForPictures(PathBuf),
    Wallpaper(PathBuf),
    WallpaperScreen(Option<String>),
    Failed(String),
    AddAKeyFor(String),
    Strike(Wanted, Option<Chord>),
    Bind(Wanted, Option<Chord>),
    Ready,
    Pack(String, Vec<Picture>),
    Network(network::Asked),
    Bluetooth(bluetooth::Asked),
    Sound(sound::Asked),
    Heard(Heard),
    Beginning(beginning::Asked),
    Defaults(defaults::Asked),
    About(Box<About>),
    CopyAbout,
    Notifiers(Notifiers),
    PowerProfiles(Option<PowerProfiles>),
    ChooseProfile(String),
    CanHibernate(bool),
    Icons(Option<Picture>, Option<Picture>),
    Faces(Painted),
    Ruled,
    AskedAgain(AskedAgain),
}

impl Choices {
    fn here() -> Self {
        let fonts = Fonts::default();

        Self {
            fonts: fonts.families(),
            fixed_fonts: fonts.fixed_families(),
            icon_themes: vde_programs::icon_themes(),
            pointer_themes: vde_programs::pointer_themes(),
            layouts: keyboard::layouts(),
        }
    }
}

impl SettingsApp {
    fn change(&mut self, change: &Change, desk: &mut Desk<Message>) {
        let before = self.settings.screens.clone();
        let folders = self.settings.folders();

        if !self.is_kept {
            change.make(&mut self.settings);
            self.look_at_the_folders(folders.as_deref(), desk);
            return;
        }

        match self.keep(change) {
            Ok(settings) => self.settings = settings,

            Err(error) => {
                change.make(&mut self.settings);
                desk.say(format!("This was not saved: {error}"));
            }
        }

        self.look_at_the_folders(folders.as_deref(), desk);

        if self.settings.screens != before {
            Known::looked_for_later(&desk.post());
        }
    }

    fn keep(&mut self, change: &Change) -> vde_config::Result<Settings> {
        let (settings, trial) = keep_under(Lock::on_settings()?, change)?;
        let Some(trial) = trial else {
            return Ok(settings);
        };

        end(self.keeping.take());

        let asking =
            env::current_exe().and_then(|own| Command::new(own).arg(keeping::ASKED_BY).spawn());

        match asking {
            Ok(asking) => {
                self.keeping = Some(asking);
                Ok(settings)
            }

            Err(error) => {
                eprintln!("vde-settings: nobody asks about the screens: {error}");
                trial.take_back()?;
                Settings::load()
            }
        }
    }

    fn wear_the_own_colour(&mut self, desk: &mut Desk<Message>) {
        let accent = self.own_colour.accent();
        let change = Change::by(move |settings| settings.accent = accent);

        self.change(&change, desk);
        self.look_at_the_folders(None, desk);
    }

    fn look_at_the_folders(&mut self, before: Option<&str>, desk: &Desk<Message>) {
        if self.settings.folders().as_deref() != before {
            self.packs.forget();
            self.packs.look(self, desk);
        }
    }

    fn look_for_the_icons(&mut self, desk: &Desk<Message>) {
        const NAME: &str = "preferences-system";
        const SIDE: u32 = 64;
        const BIG_SIDE: u32 = 96;

        let post = desk.post();
        let dress = Dress {
            theme: self.settings.icons.theme.clone(),
            folders: None,
            is_on_dark: self.settings.appearance == Appearance::Dark,
        };

        self.faces = Faces::painted_in(dress.clone(), desk.post());

        thread::spawn(move || {
            post.send(Message::Icons(
                vde_programs::icon_of(NAME, &dress, SIDE),
                vde_programs::icon_of(NAME, &dress, BIG_SIDE),
            ))
        });
    }

    fn follow_the_administrator(desk: &Desk<Message>) {
        let post = desk.post();
        let watch = match Watch::over(PathBuf::from(ADMINISTRATORS_FILE)) {
            Ok(watch) => watch,

            Err(error) => {
                eprintln!("vde-settings: changed rules of the administrator are not seen: {error}");
                return;
            }
        };

        thread::spawn(move || {
            while watch.wait().is_ok() {
                post.send(Message::Ruled);
            }
        });
    }

    fn strike(&mut self, wanted: Wanted, chord: Option<Chord>, desk: &mut Desk<Message>) {
        match self
            .shortcuts
            .struck(wanted.clone(), chord, &self.settings.keys)
        {
            Struck::Needed => desk.say(shortcuts::why_needed()),
            Struck::Always(fixed) => desk.say(shortcuts::why_always(fixed)),
            Struck::Taken(question) => desk.ask(*question),
            Struck::Free => self.bind(&wanted, chord, desk),
        }
    }

    fn bind(&mut self, wanted: &Wanted, chord: Option<Chord>, desk: &mut Desk<Message>) {
        self.shortcuts.was_given(wanted);
        self.change(&wanted.change(chord), desk);
    }

    fn look_for_notifiers(desk: &Desk<Message>) {
        let post = desk.post();

        thread::spawn(move || post.send(Message::Notifiers(Notifiers::load())));
    }

    fn turn_to(&mut self, page: Page, desk: &mut Desk<Message>) {
        self.page = page;
        self.sought.clear();

        match page {
            Page::Beginning => self.beginning.look(),
            Page::Defaults => self.defaults.look(&desk.post()),
            Page::Notifications => Self::look_for_notifiers(desk),
            Page::Appearance => self.look_at_what_is_shown(desk),
            _ => {}
        }

        self.connections.turn_to(connection_of(page), &desk.post());
    }

    fn look_at_what_is_shown(&mut self, desk: &Desk<Message>) {
        self.walls.look(
            &self.settings,
            self.wallpaper_screen.as_deref(),
            &desk.post(),
        );
        self.packs.look(self, desk);
    }

    fn aside(&self) -> Element<Message> {
        const BESIDE_A_NAME: f32 = 11.0;
        const ABOVE_A_NAME: f32 = 2.0;

        let search = sheet::search("sought", &self.sought, "Search settings", Message::Seek);
        let mut parts = Vec::new();

        for (name, pages) in Page::GROUPS {
            parts.push(Element::gap(ABOVE_A_NAME));
            parts.push(Element::around(BESIDE_A_NAME, 0.0, Element::label(name)));
            parts.extend(pages.iter().map(|page| {
                Element::Spot(Spot {
                    is_chosen: *page == self.page && self.sought.trim().is_empty(),
                    ..Spot::of(icon_of(*page), page.name(), Message::Turn(*page))
                })
            }));
        }

        Element::column(vec![
            search,
            Element::scrolled("pages", Element::column(parts)),
        ])
    }

    fn body(&self) -> Element<Message> {
        let head = [
            large(self.page.name()),
            Element::prose(self.page.about(), Tone::Faint),
        ];
        let groups = sheet_of(self.page, self)
            .groups
            .into_iter()
            .map(Group::view);

        Element::column(head.into_iter().chain(groups).collect())
    }

    fn found(&self, sought: &[String]) -> Element<Message> {
        let mut parts = vec![large("Found")];

        for page in Page::all() {
            let named = format!("{} {}", page.name(), page.about()).to_lowercase();
            let groups: Vec<(String, Vec<Element<Message>>)> = sheet_of(page, self)
                .groups
                .into_iter()
                .filter_map(|group| match group.body {
                    Body::Rows(rows) => {
                        let rows: Vec<Element<Message>> = rows
                            .into_iter()
                            .filter(|row| row.is_about(sought))
                            .map(|row| row.element)
                            .collect();

                        (!rows.is_empty()).then_some((group.name, rows))
                    }

                    Body::Free(_) => None,
                })
                .collect();

            if groups.is_empty() && !sought.iter().all(|word| named.contains(word)) {
                continue;
            }

            let is_told_apart = groups.len() > 1;

            parts.push(Element::Spot(Spot::of(
                icon_of(page),
                page.name(),
                Message::Turn(page),
            )));

            for (group, rows) in groups {
                if is_told_apart && !group.is_empty() {
                    parts.push(sheet::heading(group));
                }

                parts.push(Element::Rows(rows));
            }
        }

        if parts.len() == 1 {
            parts.push(Element::prose("Nothing is called that", Tone::Faint));
        }

        Element::column(parts)
    }

    fn options_of(&self, leaf: &str) -> Vec<(String, Message)> {
        let changes = match leaf {
            shortcuts::PROGRAM => return self.shortcuts.options(&self.sought_in_the_leaf),

            keyboard::LAYOUT => self
                .choices
                .layouts
                .iter()
                .map(|layout| (layout.name.clone(), keyboard::added(layout)))
                .collect(),

            _ => appearance::options_of(leaf, self),
        };

        changes
            .into_iter()
            .map(|(name, change)| (name, Message::Take(change)))
            .collect()
    }

    fn choose(
        desk: &Desk<Message>,
        what: &'static str,
        means: fn(PathBuf) -> Message,
        chosen: impl FnOnce() -> std::io::Result<Option<PathBuf>> + Send + 'static,
    ) {
        let post = desk.post();

        thread::spawn(move || {
            let message = match chosen() {
                Ok(Some(path)) => means(path),
                Ok(None) => return,
                Err(error) => Message::Failed(format!("No {what} can be chosen: {error}")),
            };

            post.send(message);
        });
    }

    fn show_the_numbers(&mut self, desk: &mut Desk<Message>) {
        end(self.numbers.take());

        match numbers::begin() {
            Ok(numbers) => self.numbers = Some(numbers),
            Err(error) => desk.say(format!("The numbers are not shown: {error}")),
        }
    }
}

impl App for SettingsApp {
    type Message = Message;

    fn title(&self) -> String {
        "Settings".to_owned()
    }

    fn icon(&self) -> Option<Picture> {
        self.icon.clone()
    }

    fn about(&self) -> Option<vde_toolkit::About> {
        Some(vde_toolkit::About {
            name: "Settings",
            sentence: "Changes how VDE looks and works.",
            picture: self.big_icon.clone(),
        })
    }

    fn size(&self) -> Size {
        Size {
            width: 1060,
            height: 760,
        }
    }

    fn appearance(&self) -> Option<Appearance> {
        Some(self.settings.appearance)
    }

    fn page(&self) -> String {
        self.page.name().to_owned()
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        self.look_for_the_icons(desk);
        About::look(desk.adapter().map(str::to_owned), &desk.post());

        if self.page != Page::Defaults {
            self.defaults.look(&desk.post());
        }

        if self.page != Page::Notifications {
            Self::look_for_notifiers(desk);
        }

        Self::follow_the_administrator(desk);
        self.administrator = Administrator::read();

        self.has_a_battery = Battery::is_here();
        self.has_a_lid = has_a_lid();

        let of_profiles = desk.post();

        self.profiles = Some(Profiles::watched(move |profiles| {
            of_profiles.send(Message::PowerProfiles(profiles))
        }));

        let of_hibernate = desk.post();

        Leaving::can_hibernate(move |can| {
            of_hibernate.send(Message::CanHibernate(can));
        });
        self.turn_to(self.page, desk);

        if let Some(alone) = self.alone.take() {
            let post = desk.post();

            alone.hears(move |again| post.send(Message::AskedAgain(again)));
        }
    }

    fn settled(&mut self, settings: &Settings, desk: &mut Desk<Message>) {
        let looks = |settings: &Settings| (settings.icons.theme.clone(), settings.appearance);
        let looks_else = looks(&self.settings) != looks(settings);
        let wall_is_another = !self.settings.wallpaper.is_the_same_as(&settings.wallpaper);
        let folders = self.settings.folders();
        let screens_are_others = self.settings.screens != settings.screens;

        self.settings = settings.clone();

        if looks_else {
            self.look_for_the_icons(desk);
        }

        self.look_at_the_folders(folders.as_deref(), desk);

        if wall_is_another {
            self.walls
                .look(settings, self.wallpaper_screen.as_deref(), &desk.post());
        }

        if screens_are_others {
            Known::looked_for_later(&desk.post());
        }
    }

    fn view(&self) -> Element<Message> {
        const ROOM: (f32, f32) = (36.0, 24.0);

        let sought: Vec<String> = self
            .sought
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let (key, inner) = if sought.is_empty() {
            (self.page.name(), self.body())
        } else {
            ("Found", self.found(&sought))
        };

        Element::framed(Frame {
            aside: Some(Aside {
                view: self.aside(),
                wide: self.settings.preferences.sidebar.map(|wide| wide as f32),
                resized: Rc::new(Message::Widen),
            }),
            head: None,
            body: Element::scrolled(key, Element::around(ROOM.0, ROOM.1, inner)),
            foot: None,
        })
    }

    fn theme(&self, _: Theme) -> Theme {
        self.settings.theme()
    }

    fn leaf(&self, name: &str) -> Option<Leaf<Message>> {
        const MOST: usize = 300;
        const FEW: usize = 10;
        const WIDE: f32 = 240.0;
        const TALLEST: f32 = 420.0;

        if name == accent::OWN {
            return Some(self.own_colour.leaf());
        }

        let sought = self.sought_in_the_leaf.trim().to_lowercase();
        let options = self.options_of(name);

        if options.is_empty() && name != shortcuts::PROGRAM {
            return None;
        }

        let is_searched = options.len() > FEW || !sought.is_empty() || name == shortcuts::PROGRAM;
        let chosen = appearance::chosen_of(name, &self.settings);
        let search = sheet::search(
            "sought in the leaf",
            &self.sought_in_the_leaf,
            "Search",
            Message::SeekInTheLeaf,
        );
        let (first, then): (Vec<_>, Vec<_>) = options
            .into_iter()
            .filter(|(name, _)| name.to_lowercase().contains(&sought))
            .partition(|(name, _)| name.to_lowercase().starts_with(&sought));

        let found = first
            .into_iter()
            .chain(then)
            .take(MOST)
            .map(|(text, means)| {
                let is_chosen = chosen == Some(text.as_str());

                if name == shortcuts::PROGRAM {
                    let program = self.shortcuts.program_of(&means);

                    return Element::Item(Item {
                        icon: None,
                        picture: self.faces.of(program),
                        text,
                        tone: Tone::Plain,
                        about: String::new(),
                        is_chosen,
                        means: Some(means),
                        menu: None,
                    });
                }

                Element::Entry(widgets::Entry {
                    means,
                    icon: if is_chosen {
                        widgets::Icon::Check
                    } else {
                        widgets::Icon::Blank
                    },
                    text,
                    about: String::new(),
                    chords: Vec::new(),
                    marked: None,
                })
            })
            .collect();

        Some(Leaf {
            view: Element::column(
                is_searched
                    .then_some(search)
                    .into_iter()
                    .chain([Element::scrolled("options", Element::column(found))])
                    .collect(),
            ),
            wide: WIDE,
            tallest: TALLEST,
        })
    }

    fn is_a_list(&self, leaf: &str) -> bool {
        leaf != accent::OWN
    }

    fn leaf_turned(&mut self, name: &'static str, is_open: bool, _: &mut Desk<Message>) {
        self.sought_in_the_leaf.clear();

        if is_open && name == accent::OWN {
            self.own_colour.open(&self.settings);
        }
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Turn(page) => self.turn_to(page, desk),

            Message::AskedAgain(AskedAgain { said, token }) => {
                if let Some(page) = Page::named(&said) {
                    self.turn_to(page, desk);
                }

                desk.come_forward(token.unwrap_or_default());
            }

            Message::Widen(wide) => {
                let wide = wide.map(|wide| wide.round() as u32);

                self.change(
                    &Change::by(move |settings| settings.preferences.sidebar = wide),
                    desk,
                );
            }
            Message::Seek(sought) => self.sought = sought,
            Message::SeekInTheLeaf(sought) => self.sought_in_the_leaf = sought,
            Message::Ruled => self.administrator = Administrator::read(),
            Message::Change(change) => self.change(&change, desk),

            Message::Take(change) => {
                self.change(&change, desk);
                desk.leave_the_leaf();
            }

            Message::OwnColour(part, stroke) => {
                if self.own_colour.stroke(part, stroke) {
                    self.settings.accent = self.own_colour.accent();
                } else if matches!(stroke, Stroke::Ends) {
                    self.wear_the_own_colour(desk);
                }
            }

            Message::WriteAColour(text) => {
                if self.own_colour.write(text) {
                    self.wear_the_own_colour(desk);
                }
            }

            Message::PickAScreen(name) => self.screens.pick(name),

            Message::Stroke(stroke) => {
                if let Some(change) = self.screens.stroke(stroke, &self.settings) {
                    self.change(&change, desk);
                }
            }

            Message::Screens(here) => self.screens.here = here,
            Message::ShowTheNumbers => self.show_the_numbers(desk),
            Message::ChooseAWallpaper => {
                Self::choose(desk, "picture", Message::Wallpaper, a_picture_chosen);
            }

            Message::ChooseAFolderForPictures => {
                let folder = self.settings.pictures.folder.clone();

                Self::choose(desk, "folder", Message::FolderForPictures, || {
                    a_folder_chosen(folder)
                });
            }

            Message::FolderForPictures(folder) => {
                self.change(&pages::pictures::put_into(&folder), desk);
            }

            Message::Wallpaper(path) => {
                let screen = self.wallpaper_screen.clone();
                let change = Change::by(move |settings| match &screen {
                    None => settings.wallpaper.picture = Some(path.clone()),

                    Some(name) => {
                        let entry = settings.wallpaper.screens.entry(name.clone()).or_default();

                        entry.picture = Some(path.clone());
                        entry.painted = None;
                    }
                });

                self.change(&change, desk);
                self.walls.look(
                    &self.settings,
                    self.wallpaper_screen.as_deref(),
                    &desk.post(),
                );
            }

            Message::WallpaperScreen(screen) => {
                self.wallpaper_screen = screen;
                self.walls.look(
                    &self.settings,
                    self.wallpaper_screen.as_deref(),
                    &desk.post(),
                );
            }

            Message::Failed(told) => desk.say(told),
            Message::Strike(wanted, chord) => self.strike(wanted, chord, desk),
            Message::Bind(wanted, chord) => self.bind(&wanted, chord, desk),

            Message::AddAKeyFor(command) => {
                self.shortcuts.add(command);
                desk.leave_the_leaf();
            }

            Message::Ready => {}
            Message::Pack(theme, pictures) => self.packs.learn(theme, pictures),
            Message::Icons(icon, big_icon) => {
                self.icon = icon;
                self.big_icon = big_icon;
            }
            Message::Faces(painted) => self.faces.learn(painted),
            Message::Beginning(asked) => self.beginning.take(asked, desk),

            Message::Defaults(asked) => {
                if let defaults::Asked::Loaded(openers, _) = &asked {
                    self.shortcuts.programs = openers.programs().to_vec();
                }

                self.defaults.take(asked, desk);
            }

            Message::About(about) => self.about = *about,

            Message::CopyAbout => {
                desk.copy(self.about.copied());
                desk.say("Copied");
            }

            Message::Notifiers(notifiers) => self.notifiers = notifiers,

            Message::PowerProfiles(profiles) => self.power_profiles = profiles,

            Message::ChooseProfile(profile) => {
                if let Some(profiles) = &self.profiles {
                    profiles.choose(profile);
                }
            }

            Message::CanHibernate(can) => self.can_hibernate = can,
            Message::Network(asked) => self.connections.of_the_network(asked, &desk.post()),
            Message::Bluetooth(asked) => self.connections.of_bluetooth(asked),
            Message::Sound(asked) => self.connections.of_sound(asked),
            Message::Heard(heard) => self.connections.hear(heard),
        }
    }
}

fn large(text: &str) -> Element<Message> {
    Element::Text(Text {
        text: text.to_owned(),
        size: widgets::Size::Large,
        tone: Tone::Plain,
        is_bold: true,
    })
}

fn keep_under(lock: Lock, change: &Change) -> vde_config::Result<(Settings, Option<Trial>)> {
    let mut settings = lock.read()?;

    let before = settings.screens.clone();

    change.make(&mut settings);

    let usual = Screen::default();
    let may_not_be_seen = settings
        .screens
        .iter()
        .any(|(name, screen)| screen.may_not_be_seen_as(before.get(name).unwrap_or(&usual)));
    let trial = if may_not_be_seen {
        let trial = lock.trial();

        trial.begin(&before)?;
        Some(trial)
    } else {
        None
    };

    lock.write(&settings)?;
    Ok((settings, trial))
}

fn end(child: Option<Child>) {
    if let Some(mut child) = child {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn a_folder_chosen(folder: Option<PathBuf>) -> std::io::Result<Option<PathBuf>> {
    chosen_by(&Choosing {
        title: "Choose a folder for pictures of the screen".to_owned(),
        accept: Some("Use it".to_owned()),
        wanted: vde_work::Wanted::Folders { several: false },
        folder: folder.or_else(|| env::home_dir().map(|home| home.join("Pictures"))),
        ..Choosing::default()
    })
}

fn a_picture_chosen() -> std::io::Result<Option<PathBuf>> {
    chosen_by(&Choosing {
        title: "Choose a wallpaper".to_owned(),
        accept: Some("Use it".to_owned()),
        folder: env::home_dir()
            .map(|home| home.join("Pictures"))
            .filter(|folder| folder.is_dir()),
        sorts: vec![Sort {
            name: "Pictures".to_owned(),
            rules: vec![Rule::OfAKind("image/*".to_owned())],
        }],
        ..Choosing::default()
    })
}

fn chosen_by(choosing: &Choosing) -> std::io::Result<Option<PathBuf>> {
    let mut told = Vec::new();

    choosing.told(&mut told)?;

    let arguments = [Choosing::ASKED_BY.to_owned()];
    let Some(answer) = answered_by("vde-files", arguments, &told, &Asked::default())? else {
        return Ok(None);
    };

    Ok(Chosen::heard(answer.as_slice())?.paths.into_iter().next())
}

fn main() -> ExitCode {
    vde_core::outcome("vde-settings", done())
}

fn done() -> Result<()> {
    const PAGE: &str = "--page";

    let mut said = env::args().skip(1);

    let first = said.next();

    match first.as_deref() {
        Some(keeping::ASKED_BY) => return keeping::ask(),
        Some(numbers::ASKED_BY) => return numbers::show(),
        _ => {}
    }

    let page = said.next().filter(|_| first.as_deref() == Some(PAGE));
    let alone = match Started::as_the_only("vde-settings", page.as_deref().unwrap_or_default()) {
        Ok(Started::Already) => return Ok(()),
        Ok(Started::Alone(alone)) => Some(alone),

        Err(error) => {
            eprintln!("vde-settings: nobody knows whether it is open already: {error}");
            None
        }
    };

    Ok(vde_toolkit::run(SettingsApp {
        alone,
        settings: Settings::load()?,
        choices: Choices::here(),
        screens: Screens::of(Known::all()),
        is_kept: true,
        page: page.and_then(|name| Page::named(&name)).unwrap_or_default(),
        ..SettingsApp::default()
    })?)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use vde_config::{Lock, Screen, Settings};
    use vde_core::Edge;
    use vde_theme::Appearance;
    use vde_toolkit::{App, Desk};

    use super::{Message, SettingsApp, keep_under};
    use crate::sheet::Change;

    #[test]
    fn the_width_of_the_side_is_remembered_and_put_back() {
        let mut settings = SettingsApp::default();
        let mut desk = Desk::default();

        settings.update(Message::Widen(Some(300.4)), &mut desk);

        assert_eq!(settings.settings.preferences.sidebar, Some(300));

        settings.update(Message::Widen(None), &mut desk);

        assert_eq!(settings.settings.preferences.sidebar, None);
    }

    #[test]
    fn a_change_by_another_between_two_changes_survives() {
        let folder = env::temp_dir().join(format!("vde-settings-keep-{}", process::id()));
        let path = folder.join("settings.toml");
        let first = Change::by(|settings| settings.appearance = Appearance::Light);
        let second = Change::by(|settings| settings.desks.count = 6);

        let (after_first, trial) = keep_under(Lock::on(&path).unwrap(), &first).unwrap();

        assert!(trial.is_none());
        assert_eq!(after_first.appearance, Appearance::Light);

        Settings::change_at(&path, |settings| settings.panel.edge = Edge::Top).unwrap();

        let (after_second, trial) = keep_under(Lock::on(&path).unwrap(), &second).unwrap();

        assert!(trial.is_none());
        assert_eq!(after_second.appearance, Appearance::Light);
        assert_eq!(after_second.panel.edge, Edge::Top);
        assert_eq!(after_second.desks.count, 6);
        assert_eq!(Settings::read(&path).unwrap(), after_second);

        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_trial_keeps_the_screens_from_the_file_not_an_older_copy() {
        let folder = env::temp_dir().join(format!("vde-settings-trial-{}", process::id()));
        let path = folder.join("settings.toml");
        let scaled = Screen {
            scale: Some(1.5),
            ..Screen::default()
        };

        Settings::change_at(&path, |settings| {
            settings.screens.insert("DP-1".to_owned(), scaled.clone());
        })
        .unwrap();

        let turn_off = Change::by(|settings| {
            settings.screens.entry("DP-1".to_owned()).or_default().is_on = false;
        });
        let (after, trial) = keep_under(Lock::on(&path).unwrap(), &turn_off).unwrap();
        let trial = trial.expect("a trial for turning off a screen");

        assert!(!after.screens["DP-1"].is_on);
        assert!(trial.is_on());

        trial.take_back().unwrap();

        assert_eq!(Settings::read(&path).unwrap().screens["DP-1"], scaled);

        let _ = fs::remove_dir_all(&folder);
    }
}
