mod beginning;
mod calendar;
mod emblems;
mod error;
mod faces;
mod flight;
mod hung;
mod knobs;
mod menus;
mod missed;
mod playing;
mod power;
mod quick;
mod stacks;
mod start;
mod status;
mod words;

use std::{collections::HashMap, path::PathBuf, process::ExitCode, thread, time::Instant};

use jiff::ZonedDateTime;
use vde_connections::{
    bluetooth::{self, Teeth},
    network::{self, Air},
    sound,
};
use vde_core::{Edge, Picture, Rect};
use vde_dates::{Dates, Place as OnEarth};
use vde_programs::{Dress, Entry as Program};
use vde_search::{Ending, Typed};
use vde_status::{
    Around, Brightness, Clock, Emblems, Mixer, Of, OfEmblems, Play, Players, Playing, Sound, Told,
};
use vde_toolkit::{
    App, Choice, Crew, Desk, Element, Item, Leaf, Place, Ready, Seat, Shuffle, Sign, Text, Tile,
    Tone,
    config::{Aeroplane, Arranged, Buttons, Hiding, Part, Settings},
    theme::Appearance,
    wayland::{
        Bearing, Bell, Choosing, Desks, Hides, Knob, Open, OpenWindow, OpenWindows, Summons,
    },
    widgets::{Entry, Icon},
};
use vde_work::OneSetting;

use crate::{
    calendar::Calendar,
    emblems::Shelf,
    error::{Error, Result},
    faces::{Drawing, Faces, Found, Known},
    flight::Antenna,
    hung::Hung,
    knobs::Turning,
    menus::{menu_of, menu_of_a_window, menu_of_the_panel},
    missed::Basket,
    playing::capsule,
    quick::{Night, Page, Quick, Seen},
    stacks::{Belongs, Stack, put_in_order, shuffled, stacks},
    start::{Asked, Start},
    status::{News, Status},
};

struct Sources {
    clock: Clock,
    windows: OpenWindows,
}

struct Panel {
    now: ZonedDateTime,
    dates: Dates,
    crew: Crew<Message>,
    seat: Option<Seat<Message>>,
    on: Option<String>,
    missing: Option<String>,
    open: Vec<OpenWindow>,
    order: Vec<String>,
    kept_lit_by: Option<String>,
    films: u32,
    is_asked_to_stay: bool,
    desks: Desks,
    sources: Option<Sources>,
    bell: Option<Bell>,
    stand: Stand,
    settings: Settings,
    faces: Option<Faces>,
    status: Status,
    start: Start,
    air: Air,
    teeth: Teeth,
    open_leaf: Option<&'static str>,
    basket: Basket,
    shelf: Shelf,
    players: Option<Players>,
    playing: Vec<Playing>,
    calendar: Calendar,
    turning: Turning,
    hung: Hung,
    quick: Quick,
    stands: Option<OnEarth>,
    night: Night,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stand {
    place: Place,
    screen: Option<String>,
    is_everywhere: bool,
}

#[derive(Clone, Debug)]
enum Message {
    Told(ZonedDateTime),
    ScreenCame,
    ShowWhatWasCopied,
    Open(Open),
    Pressed(OpenWindow),
    Close(Vec<OpenWindow>),
    Maximize(OpenWindow),
    Minimize(OpenWindow),
    Fill(OpenWindow),
    StayOnTop(OpenWindow),
    TakeAPicture(OpenWindow),
    Put(OpenWindow, &'static str),
    MoveTo(OpenWindow, String),
    More(OpenWindow),
    Offer(Vec<Vec<Entry<Message>>>),
    Show(u32),
    Send(Vec<OpenWindow>, Option<u32>),
    Begin(Box<Program>),
    Pin(String, bool),
    Shuffled(String, usize, Shuffle),
    PinToTheMenu(String, bool),
    Start(Asked),
    Arrange(Arranged),
    OpenTheFile(PathBuf),
    End(Ending),
    Lock,
    StopTheFilms,
    OpenTheMenu,
    Failed(String),
    Found(Found),
    Heard(News),
    ChooseProfile(String),
    Network(network::Asked),
    Bluetooth(bluetooth::Asked),
    Missed(missed::Asked),
    Quiet(bool),
    TurnTheCalendar(i32),
    OpenTheSettings(&'static str),
    ShowTheSetting(OneSetting),
    RunTyped(Typed),
    Copy(String),
    Knob(Knob),
    Run(String),
    Strike(usize),
    Sound(sound::Asked),
    Playing(Vec<Playing>),
    Play(String, Play),
    Emblems(OfEmblems),
    Emblem(emblems::Asked),
    Turned(i32),
    Quick(quick::Asked),
}

impl Stand {
    fn of(settings: &Settings) -> Self {
        Self {
            place: place_for(settings),
            screen: settings.panel.screen.clone(),
            is_everywhere: settings.panel.is_everywhere,
        }
    }
}

impl From<network::Asked> for Message {
    fn from(asked: network::Asked) -> Self {
        Self::Network(asked)
    }
}

impl From<bluetooth::Asked> for Message {
    fn from(asked: bluetooth::Asked) -> Self {
        Self::Bluetooth(asked)
    }
}

impl From<sound::Asked> for Message {
    fn from(asked: sound::Asked) -> Self {
        Self::Sound(asked)
    }
}

impl Belongs for OpenWindow {
    fn program(&self) -> &str {
        &self.app_id
    }
}

impl App for Panel {
    type Message = Message;

    fn title(&self) -> String {
        words::panel().to_owned()
    }

    fn place(&self) -> Place {
        place_for(&self.settings)
    }

    fn screen(&self) -> Option<String> {
        self.settings.panel.screen.clone()
    }

    fn settled(&mut self, settings: &Settings, desk: &mut Desk<Message>) {
        if Stand::of(settings) != self.stand {
            desk.close();
        }

        self.dates = Dates::of_the_person(settings.time.hours);

        if self.faces.is_none() || dress_of(settings) != dress_of(&self.settings) {
            let post = desk.post();

            self.faces = Some(Faces::found_by(dress_of(settings), move |found| {
                post.send(Message::Found(found))
            }));

            if let Some(faces) = &self.faces {
                faces.look_for_all();
            }
        }

        if settings.panel.pinned != self.settings.panel.pinned {
            self.order.clear();
        }

        self.settings = settings.clone();
        self.look_at_the_night();
        self.follow_the_day(desk);
        self.look_for_faces();
    }

    fn lies(&mut self, marked: &[(String, Rect)]) {
        let screen = self.on.as_deref().unwrap_or_default();

        for window in &self.open {
            let at = marked
                .iter()
                .find(|(windows, _)| windows.split('\n').any(|known| known == window.identifier))
                .map_or(Rect::default(), |(_, at)| *at);

            window.has_its_button_at(screen, at);
        }
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let Some(Sources { clock, windows }) = self.sources.take() else {
            return;
        };
        let (of_the_clock, of_windows, of_the_crew) = (desk.post(), desk.post(), desk.post());

        self.seat = Some(self.crew.joined(self.on.clone(), move |message| {
            of_the_crew.send(message);
        }));
        self.shelf.look();
        self.look_for_faces();
        clock.tell_every_minute(move |told| of_the_clock.send(Message::Told(told)));
        self.status.watch(&desk.post());
        self.basket.watch(&desk.post());
        self.air.watch(false, &desk.post());
        remember_the_flight(desk.post());
        look_where_the_computer_stands(desk.post());

        let of_the_light = desk.post();

        Brightness::watched(move |brightness| {
            of_the_light.send(Message::Quick(quick::Asked::Lit(brightness)))
        });

        let of_players = desk.post();

        self.players = Some(Players::watched(move |playing| {
            of_players.send(Message::Playing(playing))
        }));
        windows.tell(move |open| of_windows.send(Message::Open(open)));

        if self.seat.as_ref().is_some_and(Seat::is_the_first) {
            self.teeth.watch_as_default(&desk.post());
            beginning::begin_once();
        } else {
            self.teeth.watch(&desk.post());
        }

        if let Some(screen) = self.missing.take() {
            let post = desk.post();
            let watched = vde_toolkit::once_there_is_a_screen(screen, move || {
                post.send(Message::ScreenCame);
            });

            if let Err(error) = watched {
                eprintln!("vde-panel: no word of screens to come: {error}");
            }
        }
    }

    fn leaf(&self, name: &str) -> Option<Leaf<Message>> {
        match name {
            start::NAME => {
                let today = self.dates.day_in_short(self.now.date());

                Some(self.start.leaf(&self.settings, today))
            }

            missed::NAME => {
                let now = ZonedDateTime::now();
                let calendar = self.calendar.view(now.date(), self.dates);

                Some(
                    self.basket
                        .leaf(&self.settings.notifications, &now, &self.dates, calendar),
                )
            }

            quick::NAME => Some(self.quick.leaf(&self.seen())),
            _ => None,
        }
    }

    fn is_of_cards(&self, leaf: &str) -> bool {
        leaf == missed::NAME
    }

    fn backs_out(&self, leaf: &str) -> Option<Message> {
        (leaf == quick::NAME && self.air.asks_for_a_password())
            .then_some(Message::Network(network::Asked::NotNow))
    }

    fn page(&self) -> String {
        self.quick.page.name().to_owned()
    }

    fn leaf_turned(&mut self, name: &'static str, is_open: bool, desk: &mut Desk<Message>) {
        if is_open {
            self.open_leaf = Some(name);
        } else if self.open_leaf == Some(name) {
            self.open_leaf = None;
        }

        match name {
            quick::NAME if is_open => self.open_the_quick_settings(desk),
            quick::NAME => self.close_the_quick_settings(),

            missed::NAME => {
                self.basket.turned(is_open);
                self.calendar.come_back();
            }

            _ => {}
        }

        if name == start::NAME {
            let post = desk.post();

            self.start.begin(move |learned| {
                post.send(Message::Start(Asked::Learned(learned)));
            });

            if let Some(faces) = self.faces.as_ref().filter(|_| is_open) {
                faces.look_for_all();
            }
        }
    }

    fn menu(&self) -> Vec<Vec<Entry<Message>>> {
        menu_of_the_panel()
    }

    fn view(&self) -> Element<Message> {
        let parts = self.settings.panel.parts.iter().flat_map(|part| {
            if self.has_the_day_above_the_time() && *part == Part::Day {
                Vec::new()
            } else {
                self.shown(*part)
            }
        });

        if is_upright(&self.settings) {
            Element::column(parts.collect())
        } else {
            Element::row(parts.collect())
        }
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        self.take_in(message, desk);
        self.keep_time(desk);
    }
}

impl Sources {
    fn new() -> Result<Self> {
        Ok(Self {
            clock: Clock::new().map_err(|source| Error::NoClock { source })?,
            windows: OpenWindows::watched().map_err(vde_toolkit::Error::from)?,
        })
    }
}

impl Panel {
    fn new(
        settings: Settings,
        crew: Crew<Message>,
        on: Option<String>,
        sources: Option<Sources>,
        emblems: Option<Emblems>,
    ) -> Self {
        Self {
            crew,
            seat: None,
            on,
            missing: None,
            now: ZonedDateTime::now(),
            dates: Dates::default(),
            open: Vec::new(),
            order: Vec::new(),
            kept_lit_by: None,
            films: 0,
            is_asked_to_stay: false,
            desks: Desks::default(),
            bell: sources.as_ref().map(|sources| sources.windows.bell()),
            faces: None,
            stand: Stand::of(&settings),
            settings,
            sources,
            status: Status::default(),
            start: Start::default(),
            air: Air::default(),
            teeth: Teeth::default(),
            open_leaf: None,
            basket: Basket::default(),
            shelf: Shelf::of(emblems),
            players: None,
            playing: Vec::new(),
            calendar: Calendar::default(),
            turning: Turning::default(),
            hung: Hung::default(),
            quick: Quick::default(),
            stands: None,
            night: Night::default(),
        }
    }

    fn follow_the_day(&mut self, desk: &mut Desk<Message>) {
        let day = self.settings.day;
        let hour = self.now.hour().unsigned_abs().into();

        let appearance = day.appearance_at(hour);

        if day.follows && self.settings.appearance != appearance {
            self.change(|settings| settings.appearance = appearance, desk);
        }
    }

    fn look_at_the_night(&mut self) {
        self.night = Night::of(
            &self.settings.night_light,
            self.stands.as_ref(),
            &self.dates,
            &self.now,
        );
    }

    fn ring(&self, rung: impl FnOnce(&Bell)) {
        if let Some(bell) = &self.bell {
            rung(bell);
        }
    }

    fn play(&self, play: Play) {
        if let Some(players) = &self.players {
            players.play(play);
        }
    }

    fn mix(&self, done: impl FnOnce(&Mixer)) {
        if let Some(mixer) = self.status.mixer() {
            done(mixer);
        }
    }

    fn turn(&mut self, knob: Knob) {
        const A_NOTCH: f32 = 0.05;

        let brighten = |by| {
            if let Some(says) = self.basket.says() {
                knobs::brighten(by, move |said| says.say(said));
            }
        };
        let input = self.status.sound().and_then(Sound::input);

        match knob {
            Knob::Louder => self.mix(|mixer| mixer.raise(A_NOTCH)),
            Knob::Quieter => self.mix(|mixer| mixer.raise(-A_NOTCH)),
            Knob::Silent => self.mix(Mixer::mute_or_not_the_output),
            Knob::Brighter => brighten(A_NOTCH),
            Knob::Darker => brighten(-A_NOTCH),
            Knob::PlayOrPause => self.play(Play::PlayOrPause),
            Knob::Stop => self.play(Play::Stop),
            Knob::Next => self.play(Play::Next),
            Knob::Previous => self.play(Play::Previous),
            Knob::Picture => knobs::take_a_picture("part"),
            Knob::PictureOfTheScreen => knobs::take_a_picture("screen"),
            Knob::PictureOfTheWindow => knobs::take_a_picture("window"),

            Knob::Microphone => {
                if let Some(input) = input {
                    self.mix(|mixer| mixer.mute_or_not(Of::Input(input.index)));
                }
            }
        }

        self.turning.turned(knob);
        self.say_what_was_turned();
    }

    fn say_what_was_turned(&mut self) {
        let sound = self.status.sound();
        let said = self
            .turning
            .told_of(sound.and_then(Sound::output), sound.and_then(Sound::input));

        if let (Some(said), Some(says)) = (said, self.basket.says()) {
            says.say(said);
        }
    }

    fn look_for_faces(&mut self) {
        if let Some(faces) = &mut self.faces {
            let players = self
                .status
                .sound()
                .into_iter()
                .flat_map(|sound| &sound.players)
                .filter_map(|player| player.icon.as_deref());
            let open = self.open.iter().map(|window| window.app_id.as_str());
            let pinned = self.settings.panel.pinned.iter().map(String::as_str);

            let lit = self.kept_lit_by.as_deref();

            let playing = self
                .playing
                .iter()
                .filter_map(|playing| playing.icon.as_deref());

            faces.look_for(pinned.chain(open).chain(players).chain(playing).chain(lit));
            faces.look_for_drawings(
                self.shelf
                    .drawings()
                    .chain(self.playing.iter().filter_map(playing::cover_of))
                    .chain(self.open.iter().filter_map(|window| {
                        Some(Drawing {
                            name: window.icon_name.clone()?,
                            folder: None,
                        })
                    })),
            );
        }
    }

    fn keep(
        &mut self,
        kept: impl FnOnce(&mut Settings) -> &mut Vec<String>,
        program: &str,
        is_pinned: bool,
        desk: &mut Desk<Message>,
    ) {
        let change = |settings: &mut Settings| {
            let kept = kept(settings);

            kept.retain(|known| known != program);

            if is_pinned {
                kept.push(program.to_owned());
            }
        };

        self.change(change, desk);
        self.look_for_faces();
    }

    fn keep_the_order(&mut self, desk: &mut Desk<Message>) {
        let order = self.order.clone();
        let place = move |program: &String| {
            order
                .iter()
                .position(|known| known == program)
                .unwrap_or(order.len())
        };

        if !self.settings.panel.pinned.is_sorted_by_key(&place) {
            self.change(|settings| settings.panel.pinned.sort_by_key(place), desk);
        }
    }

    fn change(&mut self, change: impl FnOnce(&mut Settings), desk: &mut Desk<Message>) {
        match Settings::change(change) {
            Ok(settings) => {
                self.settings = settings;
                self.look_at_the_night();
            }

            Err(error) => self.warn(error.to_string(), desk),
        }
    }

    fn warn(&self, of: String, desk: &mut Desk<Message>) {
        match self.basket.says() {
            Some(says) => says.warn(of),
            None => desk.say(of),
        }
    }

    fn run(&self, command: &str, desk: &mut Desk<Message>) {
        let environment = vde_toolkit::said_to_a_new_program();
        let known = vde_programs::of_a_file(command);

        let done = match &known {
            Some(program) => vde_programs::start(program, &environment),
            None => vde_programs::run(command, &environment),
        };

        if let Err(error) = done {
            self.warn(error.to_string(), desk);
        }
    }

    fn open_the_settings(&self, page: &str, setting: Option<&str>, desk: &mut Desk<Message>) {
        if let Some(settings) = vde_search::settings_at(page, setting) {
            self.begin_the(&settings, desk);
        }
    }

    fn strike(&self, place: usize, desk: &mut Desk<Message>) {
        let stacks = self.stacks();
        let Some(stack) = stacks.get(place) else {
            return;
        };
        let active = stack.windows.iter().position(|window| window.is_active);

        match (stack.windows.as_slice(), active) {
            ([], _) => {
                if let Some(program) = self.known(stack).entry {
                    self.begin_the(&program, desk);
                }
            }

            ([window], Some(_)) => window.minimize(),

            (windows, active) => {
                let next = active.map_or(0, |at| (at + 1) % windows.len());

                windows[next].activate();
            }
        }
    }

    fn begin_the(&self, program: &Program, desk: &mut Desk<Message>) {
        let begun = vde_programs::start(program, &vde_toolkit::said_to_a_new_program());

        self.has_begun(begun, desk);
    }

    fn has_begun(&self, begun: vde_programs::Result<()>, desk: &mut Desk<Message>) {
        match begun {
            Ok(()) => desk.leave_the_leaf(),
            Err(error) => self.warn(error.to_string(), desk),
        }
    }

    const fn is_quiet(&self) -> bool {
        self.settings.notifications.is_quiet
    }

    fn can_show_bluetooth(&self) -> bool {
        let is_free = match self.open_leaf {
            None => true,

            Some(open) => {
                open == quick::NAME
                    && self.quick.page == Page::Home
                    && !self.air.asks_for_a_password()
            }
        };

        is_free
            && self.settings.panel.parts.contains(&Part::Signs)
            && self.teeth.sign::<Message>().is_some()
    }

    fn shown(&self, part: Part) -> Vec<Element<Message>> {
        const HALF: f32 = 0.5;

        let is_upright = is_upright(&self.settings);
        let whole = |element| {
            if is_upright {
                Element::middle(element)
            } else {
                element
            }
        };

        match part {
            Part::Start => {
                let start = Element::icon(Icon::Start, None).raises(start::NAME);

                vec![whole(start.told(words::programs()))]
            }

            Part::Desks if is_upright => self.pager(),

            Part::Desks => {
                let pager = self.pager();
                let has_a_neighbour = !self.stacks().is_empty()
                    && self
                        .settings
                        .panel
                        .parts
                        .windows(2)
                        .any(|pair| pair == [Part::Desks, Part::Windows]);

                let fence = (!pager.is_empty() && has_a_neighbour).then_some(Element::Fence(HALF));

                pager.into_iter().chain(fence).collect()
            }

            Part::Windows => self.buttons(),
            Part::Space => vec![Element::Spread],

            Part::Clipboard => {
                let clipboard = Element::icon(Icon::Paste, Some(Message::ShowWhatWasCopied));

                vec![whole(clipboard.told(words::what_you_copied()))]
            }

            Part::Signs => {
                let of_programs = self
                    .shelf
                    .signs(|drawing| self.faces.as_ref()?.drawn(drawing))
                    .into_iter()
                    .map(whole);
                let of_the_music = self
                    .quick
                    .in_the_bar(&self.playing)
                    .filter(|_| !is_upright)
                    .map(|playing| capsule(playing, self.faces.as_ref()));
                let signs = self
                    .status
                    .signs(
                        [self.what_is_filmed(), self.what_keeps_the_screens_lit()],
                        of_the_music,
                        self.teeth.sign(),
                        self.basket.sign(self.is_quiet()),
                        is_upright,
                    )
                    .into_iter()
                    .map(whole);

                of_programs.chain(signs).collect()
            }

            Part::Day if is_upright => Vec::new(),

            Part::Day => {
                vec![
                    Element::toned(self.dates.day_in_short(self.now.date()), Tone::Faint)
                        .raises(missed::NAME),
                ]
            }

            Part::Time if self.has_the_day_above_the_time() => {
                let small = |text| Text {
                    text,
                    size: vde_toolkit::widgets::Size::Small,
                    tone: Tone::Faint,
                    is_bold: false,
                };
                let lines = vec![
                    Text {
                        text: self.dates.time(self.now.time()),
                        is_bold: true,
                        ..Text::default()
                    },
                    small(self.dates.day_in_short(self.now.date())),
                ];

                vec![
                    Element::Lines(lines)
                        .raises(missed::NAME)
                        .told(self.dates.date(self.now.date())),
                ]
            }

            Part::Time => {
                let time = Element::Text(Text {
                    text: self.dates.time(self.now.time()),
                    size: if is_upright {
                        vde_toolkit::widgets::Size::Small
                    } else {
                        vde_toolkit::widgets::Size::Plain
                    },
                    ..Text::default()
                });
                let time = time.raises(missed::NAME);

                vec![whole(time.told(self.dates.date(self.now.date())))]
            }
        }
    }

    fn has_the_day_above_the_time(&self) -> bool {
        const THICK_ENOUGH: u32 = 46;

        let panel = &self.settings.panel;
        let parts = &panel.parts;
        let are_beside_each_other = parts
            .iter()
            .position(|part| *part == Part::Day)
            .is_some_and(|at| parts.get(at + 1) == Some(&Part::Time));

        !is_upright(&self.settings) && panel.thick() >= THICK_ENOUGH && are_beside_each_other
    }

    fn pager(&self) -> Vec<Element<Message>> {
        const ROOM_FOR_TWO: u32 = 48;

        let Desks {
            count,
            shown,
            asking,
            ..
        } = self.desks;

        if count < 2 {
            return Vec::new();
        }

        let choices: Vec<Choice<Message>> = (1..=count)
            .map(|number| Choice {
                text: number.to_string(),
                tone: if asking & 1_u32.unbounded_shl(number - 1) != 0 {
                    Tone::Warning
                } else if number == shown {
                    Tone::Plain
                } else {
                    Tone::Faint
                },
                means: Message::Show(number),
            })
            .collect();
        let chosen = shown.saturating_sub(1) as usize;

        if !is_upright(&self.settings) {
            return vec![Element::Choices(choices, Some(chosen))];
        }

        let beside_one_another = if thickness_of(&self.settings) < ROOM_FOR_TWO {
            1
        } else {
            2
        };
        let rows = choices
            .chunks(beside_one_another)
            .zip(0..)
            .map(|(row, place)| {
                let is_in_it = chosen / beside_one_another == place;
                let chosen = is_in_it.then_some(chosen % beside_one_another);

                Element::middle(Element::Choices(row.to_vec(), chosen))
            })
            .collect();

        vec![Element::column(rows)]
    }

    fn buttons(&self) -> Vec<Element<Message>> {
        let stacks = self.stacks();
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let button = |stack: &'_ Stack<OpenWindow>, nth: usize| {
            let program = stack.program.clone();
            let windows: Vec<&str> = stack
                .windows
                .iter()
                .map(|window| window.identifier.as_str())
                .collect();
            let button = self.button_of(stack).marked(windows.join("\n"));

            if program.is_empty() {
                return button;
            }

            button.shuffled(format!("{program}\n{nth}"), move |shuffle| {
                Message::Shuffled(program.clone(), nth, shuffle)
            })
        };

        stacks
            .iter()
            .map(|stack| {
                let next = seen.entry(&stack.program).or_default();
                let nth = std::mem::replace(next, *next + 1);

                button(stack, nth)
            })
            .collect()
    }

    fn what_is_filmed(&self) -> Option<(Sign<Message>, String)> {
        let sign = Sign {
            tone: Tone::Danger,
            means: Some(Message::StopTheFilms),
            ..Sign::of(Icon::Film)
        };

        (self.films > 0).then(|| (sign, words::being_filmed().to_owned()))
    }

    fn what_keeps_the_screens_lit(&self) -> Option<(Sign<Message>, String)> {
        let program = self.kept_lit_by.as_deref()?;
        let known = self.faces.as_ref().and_then(|faces| faces.of(program));

        let name = known.and_then(Known::name).unwrap_or(program);
        let sign = Sign {
            tone: Tone::Faint,
            ..Sign::of(Icon::Sun)
        };

        Some((sign, words::keeps_lit(name)))
    }

    fn shows_names(&self) -> bool {
        self.settings.panel.buttons == Buttons::Names && !is_upright(&self.settings)
    }

    fn look_for_the_hung(&mut self) {
        if !self.seat.as_ref().is_some_and(Seat::is_the_first) {
            return;
        }

        let faces = self.faces.as_ref();

        self.hung.look_at(&self.open, |window| {
            faces
                .and_then(|faces| faces.of(&window.app_id)?.name().map(str::to_owned))
                .unwrap_or_else(|| title_of(window).to_owned())
        });
    }

    fn stacks(&self) -> Vec<Stack<OpenWindow>> {
        let panel = &self.settings.panel;

        let is_shown = |window: &&OpenWindow| {
            let is_on_the_screen = !panel.is_everywhere
                || !panel.shows_only_its_windows
                || self.on.as_ref() == Some(&window.screen);

            window.is_here && is_on_the_screen
        };
        let shown: Vec<OpenWindow> = self.open.iter().filter(is_shown).cloned().collect();
        let mut all = stacks(&shown, &panel.pinned, panel.is_stacked, |program| {
            self.faces
                .as_ref()
                .map_or(program, |faces| faces.id_of(program))
                .to_owned()
        });

        put_in_order(&mut all, &self.order);
        all
    }

    fn stays_for_whoever_asks(&mut self, desk: &mut Desk<Message>) {
        let is_asked = self
            .open
            .iter()
            .any(|window| window.is_here && window.asks_to_be_seen);

        if std::mem::replace(&mut self.is_asked_to_stay, is_asked) != is_asked {
            desk.stays(is_asked);
        }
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

    fn icon_of(&self, window: &OpenWindow) -> Option<Picture> {
        let named = window.icon_name.as_deref().and_then(|name| {
            self.faces.as_ref()?.drawn(&Drawing {
                name: name.to_owned(),
                folder: None,
            })
        });

        named.or_else(|| window.icon.clone())
    }

    fn picture_of(&self, stack: &Stack<OpenWindow>, known: &Known) -> Option<Picture> {
        match stack.windows.as_slice() {
            [window] if known.entry.is_some() && window.icon_name.is_none() => {
                known.picture.clone().or_else(|| self.icon_of(window))
            }

            [window] => self.icon_of(window).or_else(|| known.picture.clone()),
            [window, ..] => known.picture.clone().or_else(|| self.icon_of(window)),
            [] => known.picture.clone(),
        }
    }

    fn button_of(&self, stack: &Stack<OpenWindow>) -> Element<Message> {
        const WIDEST: f32 = 200.0;
        const AROUND: u32 = 8;

        let known = self.known(stack);
        let picture = self.picture_of(stack, &known);
        let name = name_of(stack, &known);
        let is_chosen = stack.windows.iter().any(|window| window.is_active);
        let asks_to_be_seen = stack.windows.iter().any(|window| window.asks_to_be_seen);
        let means = match (stack.windows.as_slice(), &known.entry) {
            ([], Some(program)) => Some(Message::Begin(Box::new(program.clone()))),
            ([window], _) => Some(Message::Pressed(window.clone())),
            _ => None,
        };
        let menu = menu_of(stack.clone(), known.entry.clone(), self.desks.count);

        if stack.windows.is_empty() || !self.shows_names() {
            return Element::Tile(Tile {
                name,
                icon: Icon::Window,
                picture,
                side: (thickness_of(&self.settings) - AROUND) as f32,
                count: stack.windows.len(),
                is_chosen,
                asks_to_be_seen,
                means,
                menu: Some(menu),
            });
        }

        let count = stack.windows.len();
        let item = Item {
            icon: None,
            picture,
            text: name,
            tone: if asks_to_be_seen {
                Tone::Warning
            } else if stack.windows.iter().all(|window| window.is_minimized) {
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

    fn take_in(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Told(now) => {
                self.now = now;
                self.look_at_the_night();
                self.follow_the_day(desk);
            }

            Message::ScreenCame => desk.close(),
            Message::ShowWhatWasCopied => self.ring(|bell| bell.ring(Choosing::OfWhatWasCopied)),

            Message::Open(open) => {
                self.desks = open.desks_on(self.on.as_deref());
                self.open = open.windows;
                self.kept_lit_by = open.kept_lit_by;
                self.films = open.films;
                self.stays_for_whoever_asks(desk);

                if let Some(menu) = open.menu
                    && self.on.as_ref().is_none_or(|on| *on == menu.screen)
                {
                    desk.offer_at(
                        menu_of_a_window(&menu.of, self.desks.count, &self.settings.keys),
                        menu.at,
                    );
                }

                self.look_for_faces();
                self.look_for_the_hung();
            }

            Message::Found(Found::All(programs)) => self.start.learn(programs),

            Message::Found(Found::Program(program, known)) => {
                if let Some(faces) = &mut self.faces {
                    faces.learn(program, *known);
                }
            }

            Message::Found(Found::Drawing(drawing, picture)) => {
                if let Some(faces) = &mut self.faces {
                    faces.learn_a_drawing(drawing, picture);
                }
            }

            Message::Playing(playing) => {
                self.playing = playing;
                self.look_for_faces();
            }

            Message::Play(player, play) => {
                if matches!(play, Play::PlayOrPause) {
                    self.quick.paused_here(player.clone());
                }

                if let Some(players) = &self.players {
                    players.play_on(player, play);
                }
            }

            Message::Emblems(OfEmblems::All(all)) => {
                self.shelf.learn(all);
                self.look_for_faces();
            }

            Message::Emblems(OfEmblems::HasOnlyAMenu(key)) => desk.offer(self.shelf.menu_of(&key)),

            Message::Emblem(asked) => {
                if let Some(menu) = self.shelf.take(asked) {
                    desk.offer(menu);
                }
            }

            Message::Pressed(window) if window.is_active => window.minimize(),
            Message::Pressed(window) => window.activate(),
            Message::Minimize(window) => window.minimize(),
            Message::Maximize(window) => window.maximize(),
            Message::Fill(window) => window.fill(),
            Message::StayOnTop(window) => window.stay_on_top(!window.stays_on_top),
            Message::TakeAPicture(window) => knobs::take_a_picture_of(&window),
            Message::Put(window, tile) => window.put(tile),
            Message::MoveTo(window, screen) => window.move_to(&screen),
            Message::Offer(menu) => desk.offer(menu),

            Message::More(window) => {
                desk.offer(menu_of_a_window(
                    &window,
                    self.desks.count,
                    &self.settings.keys,
                ));
            }

            Message::Close(windows) => {
                for window in &windows {
                    if window.is_hung {
                        window.end();
                    } else {
                        window.close();
                    }
                }
            }

            Message::Show(desk) => self.desks.show(desk),

            Message::Send(windows, desk) => {
                for window in &windows {
                    window.send(desk);
                }
            }

            Message::Heard(news) => {
                self.status.hear(news);
                self.quick.hear_the_network(self.status.network());
                self.land_if_everything_is_on();
                self.say_what_was_turned();
                self.look_for_faces();
            }

            Message::ChooseProfile(profile) => self.status.choose_profile(profile),

            Message::Bluetooth(asked) => {
                let is_asked = matches!(asked, bluetooth::Asked::Heard(Told::Asked(_)));

                self.teeth.take(asked);
                self.land_if_everything_is_on();

                if is_asked && !self.teeth.is_open() {
                    if self.can_show_bluetooth() {
                        self.show_the_question(desk);
                    } else {
                        self.teeth.take(bluetooth::Asked::Answer(false));
                    }
                }
            }

            Message::Missed(asked) => self.basket.take(asked),
            Message::TurnTheCalendar(months) => self.calendar.turn(months),

            Message::Quiet(is_quiet) => {
                self.change(|settings| settings.notifications.is_quiet = is_quiet, desk);
            }

            Message::Knob(knob) => self.turn(knob),
            Message::Run(command) => self.run(&command, desk),
            Message::OpenTheSettings(page) => self.open_the_settings(page, None, desk),
            Message::ShowTheSetting(setting) => {
                self.open_the_settings(&setting.page, Some(&setting.id()), desk);
            }
            Message::Copy(text) => {
                desk.copy(text);
                desk.leave_the_leaf();
            }

            Message::RunTyped(typed) => {
                let begun =
                    vde_programs::begin(&typed.entry(), &vde_toolkit::said_to_a_new_program());

                self.has_begun(begun, desk);
            }

            Message::Strike(place) => self.strike(place, desk),

            Message::Network(asked) => {
                let is_heard = matches!(asked, network::Asked::Heard(_));

                self.air.take(asked, &desk.post());

                if is_heard && self.open_leaf != Some(quick::NAME) {
                    self.air.end();
                }
            }

            Message::Quick(asked) => self.asked_of_quick(asked, desk),
            Message::Sound(asked) => self.mix(|mixer| asked.of(mixer)),
            Message::Turned(down) => self.status.turn_the_sound(down),
            Message::OpenTheMenu => desk.raise(start::NAME),
            Message::Failed(why) => self.warn(why, desk),
            Message::Begin(program) => self.begin_the(&program, desk),

            Message::Start(Asked::First) => {
                if let Some(meant) = self.start.first() {
                    self.take_in(meant, desk);
                }
            }

            Message::Start(Asked::Typed(typed)) => {
                let post = desk.post();

                self.start.search.seek(typed.clone(), move |learned| {
                    post.send(Message::Start(Asked::Learned(learned)));
                });
                self.start.take(Asked::Typed(typed));
            }

            Message::Arrange(arranged) => {
                self.change(|settings| settings.start.arranged = arranged, desk);
            }

            Message::OpenTheFile(path) => open_the_file(path, desk),

            Message::Start(asked) => self.start.take(asked),

            Message::StopTheFilms => self.ring(Bell::stop_the_films),

            Message::Lock => {
                desk.leave_the_leaf();
                self.ring(Bell::lock);
            }

            Message::End(ending) => {
                desk.leave_the_leaf();

                match ending {
                    Ending::LogOut => self.ring(Bell::leave),

                    Ending::Machine(leaving) => {
                        let post = desk.post();

                        leaving.begin(move |why| {
                            post.send(Message::Failed(why));
                        });
                    }
                }
            }

            Message::Pin(program, is_pinned) => {
                self.keep(
                    |settings| &mut settings.panel.pinned,
                    &program,
                    is_pinned,
                    desk,
                );
            }

            Message::Shuffled(program, nth, Shuffle::To(place)) => {
                self.order = shuffled(&self.stacks(), &program, nth, place);
            }

            Message::Shuffled(.., Shuffle::LetGo) => self.keep_the_order(desk),

            Message::PinToTheMenu(program, is_pinned) => {
                self.keep(
                    |settings| &mut settings.start.pinned,
                    &program,
                    is_pinned,
                    desk,
                );
            }
        }
    }

    fn seen(&self) -> Seen<'_> {
        Seen {
            sound: self.status.sound(),
            network: self.status.network(),
            battery: self.status.battery(),
            profiles: self.status.power_profiles(),
            air: &self.air,
            teeth: &self.teeth,
            playing: &self.playing,
            faces: self.faces.as_ref(),
            is_quiet: self.is_quiet(),
            night: self.night.clone(),
            now: Instant::now(),
        }
    }

    fn open_the_quick_settings(&mut self, desk: &mut Desk<Message>) {
        self.watch_the_air(self.quick.page == Page::Wifi, desk);

        if self.quick.page == Page::Bluetooth {
            self.teeth.turned(true);
        }

        if let Some(players) = &self.players {
            players.look();
        }

        if self.is_running() {
            remember_the_flight(desk.post());
        }
    }

    fn watch_the_air(&mut self, looks: bool, desk: &mut Desk<Message>) {
        if self.is_running() {
            self.air.watch(looks, &desk.post());
        }
    }

    fn close_the_quick_settings(&mut self) {
        if self.quick.page == Page::Bluetooth {
            self.teeth.turned(false);
        }

        self.air.end();
        self.quick.close();
    }

    const fn is_running(&self) -> bool {
        self.seat.is_some()
    }

    fn turn_to_the_page(&mut self, page: Page, desk: &mut Desk<Message>) {
        let left = self.quick.page;

        self.quick.go(page);

        if left == page {
            return;
        }

        match left {
            Page::Bluetooth => self.teeth.turned(false),

            Page::Wifi => {
                self.air.leave_the_password();
                self.watch_the_air(false, desk);
            }

            _ => {}
        }

        match page {
            Page::Bluetooth => self.teeth.turned(true),
            Page::Wifi => self.watch_the_air(true, desk),
            _ => {}
        }
    }

    fn show_the_question(&mut self, desk: &mut Desk<Message>) {
        if self.open_leaf == Some(quick::NAME) {
            self.turn_to_the_page(Page::Bluetooth, desk);
        } else {
            self.quick.go(Page::Bluetooth);
            desk.raise(quick::NAME);
        }
    }

    fn asked_of_quick(&mut self, asked: quick::Asked, desk: &mut Desk<Message>) {
        match asked {
            quick::Asked::Go(page) => self.turn_to_the_page(page, desk),
            quick::Asked::Unfold(fold) => self.quick.unfold(fold),
            quick::Asked::ShowPlayers(shows) => self.quick.show_players(shows),
            quick::Asked::ChoosePlayer(player) => self.quick.choose(player),

            quick::Asked::Seek(player, to) => {
                self.quick.sought(player.clone(), to, Instant::now());

                if let Some(players) = &self.players {
                    players.seek(player, to);
                }
            }

            quick::Asked::Brighten(share) => self.quick.brighten(share),
            quick::Asked::Lit(brightness) => self.quick.lit(brightness),

            quick::Asked::TurnWifi(is_on) => {
                self.quick.want_wifi(is_on);
                Around::turn(is_on);
            }

            quick::Asked::Fly(is_on) => self.fly(is_on),

            quick::Asked::Warm(is_on) => {
                self.change(|settings| settings.night_light.is_on = is_on, desk);
            }

            quick::Asked::Stands(place) => {
                self.stands = place;
                self.look_at_the_night();
            }

            quick::Asked::Remembered(before) => {
                self.quick.flight.remembered(before);
                self.land_if_everything_is_on();
            }

            quick::Asked::Tick => {}
        }
    }

    fn fly(&mut self, is_on: bool) {
        let antennas = quick::antennas(&self.seen());
        let turned = self.quick.flight.turn(is_on, antennas);

        keep_the_flight(self.quick.flight.to_be_kept());

        for (antenna, is_on) in turned {
            match antenna {
                Antenna::Wifi => Around::turn(is_on),
                Antenna::Broadband => Around::turn_broadband(is_on),
                Antenna::Bluetooth => self.teeth.take(bluetooth::Asked::Turn(is_on)),
            }
        }
    }

    fn land_if_everything_is_on(&mut self) {
        let antennas = quick::antennas(&self.seen());

        if self.quick.flight.hear(antennas) {
            keep_the_flight(None);
        }
    }

    fn keep_time(&mut self, desk: &mut Desk<Message>) {
        let moves = self.open_leaf == Some(quick::NAME) && self.quick.moves(&self.playing);
        let post = desk.post();

        self.quick.keep_time_for(moves, |goes_on| {
            quick::tick_every_second(post.clone(), goes_on)
        });
    }
}

fn remember_the_flight(post: vde_toolkit::Post<Message>) {
    thread::spawn(move || {
        let before = Aeroplane::place().and_then(|path| Aeroplane::load_from(&path));

        post.send(Message::Quick(quick::Asked::Remembered(before)));
    });
}

fn look_where_the_computer_stands(post: vde_toolkit::Post<Message>) {
    thread::spawn(move || {
        let place = OnEarth::of_the_time_zone();

        post.send(Message::Quick(quick::Asked::Stands(place)));
    });
}

fn keep_the_flight(before: Option<Aeroplane>) {
    let Some(path) = Aeroplane::place().filter(|_| !cfg!(test)) else {
        return;
    };

    thread::spawn(move || {
        if let Err(error) = Aeroplane::keep_at(&path, before) {
            eprintln!("vde-panel: what aeroplane mode turned off is not remembered: {error}");
        }
    });
}

fn open_the_file(path: PathBuf, desk: &mut Desk<Message>) {
    let (post, environment) = (desk.post(), vde_toolkit::said_to_a_new_program());

    desk.leave_the_leaf();
    thread::spawn(move || {
        if let Err(error) = vde_search::open(&path, &environment) {
            post.send(Message::Failed(error.to_string()));
        }
    });
}

fn thickness_of(settings: &Settings) -> u32 {
    const LEAST_UPRIGHT: u32 = 36;

    let thick = settings.panel.thick();

    if is_upright(settings) {
        thick.max(LEAST_UPRIGHT)
    } else {
        thick
    }
}

const fn is_upright(settings: &Settings) -> bool {
    matches!(settings.panel.edge, Edge::Left | Edge::Right)
}

fn place_for(settings: &Settings) -> Place {
    const FLOATS_BY: u32 = 8;
    const SHADE: u32 = 12;

    let floats = if settings.panel.floats { FLOATS_BY } else { 0 };
    let shades = if settings.panel.floats { SHADE } else { 0 };

    Place::Panel {
        edge: settings.panel.edge,
        thickness: thickness_of(settings),
        bearing: Bearing {
            floats,
            shades,
            hides: match settings.panel.hides {
                Hiding::Never => Hides::Never,
                Hiding::WhenTouched => Hides::WhenTouched,
                Hiding::Always => Hides::Always,
            },
        },
        yields: settings.panel.makes_way,
    }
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
        .unwrap_or(words::untitled())
}

fn dress_of(settings: &Settings) -> Dress {
    Dress {
        theme: settings.icons.theme.clone(),
        folders: settings.folders(),
        is_on_dark: settings.appearance == Appearance::Dark,
        accent: Some(settings.accent_on_dark()),
    }
}

fn main() -> ExitCode {
    vde_toolkit::config::speak();
    vde_core::outcome("vde-panel", done())
}

fn done() -> Result<()> {
    let ready = Ready::new()?;
    let crew = Crew::default();

    let of_emblems = crew.clone();
    let emblems = Emblems::watched(move |of| of_emblems.tell_all(&of.into()));

    knobs::watch(crew.clone());
    watch_for_the_menu(crew.clone());

    loop {
        let settings = ready.settings().as_ref().clone();

        if settings.panel.is_everywhere {
            let (crew, emblems) = (crew.clone(), emblems.clone());

            vde_toolkit::run_on_each_named_screen(move |screen| {
                let sources = Sources::new()
                    .inspect_err(|error| eprintln!("vde-panel: {error}"))
                    .ok();

                Panel::new(
                    settings.clone(),
                    crew.clone(),
                    screen,
                    sources,
                    Some(emblems.clone()),
                )
            })?;
        } else {
            let missing = settings
                .panel
                .screen
                .clone()
                .filter(|screen| !ready.has_screen(screen));

            let is_bound = settings.panel.screen.is_some() && missing.is_none();
            let ended = ready.run(Panel {
                missing,
                ..Panel::new(
                    settings,
                    crew.clone(),
                    None,
                    Some(Sources::new()?),
                    Some(emblems.clone()),
                )
            });

            match ended {
                Err(vde_toolkit::Error::ScreenGone { .. }) if is_bound => {}
                ended => ended?,
            }
        }
    }
}

fn watch_for_the_menu(crew: Crew<Message>) {
    thread::spawn(move || {
        let Ok(mut summons) = Summons::awaited(Choosing::FromAMenu) else {
            return;
        };

        while let Ok(screen) = summons.wait() {
            crew.tell_the_one_on(&screen, Message::OpenTheMenu);
        }
    });
}

#[cfg(test)]
mod tests {
    use vde_connections::{bluetooth, network};
    use vde_core::Edge;
    use vde_status::{Answer, Asking, Bluetooth, Lock, Nearby, Question, Told};
    use vde_toolkit::{
        App, Desk, Place,
        config::{Buttons, Part, Settings},
    };

    use super::{Crew, Message, Panel, first_said, place_for, quick};

    #[test]
    fn a_window_without_a_title_is_named_after_its_program() {
        assert_eq!(first_said("Notes", "org.example.editor"), "Notes");
        assert_eq!(first_said(" ", "org.example.editor"), "org.example.editor");
        assert_eq!(first_said("", ""), "Untitled");
    }

    #[test]
    fn an_upright_panel_is_slim_whatever_its_windows_are_shown_by() {
        let thickness = |edge, buttons| {
            let mut settings = Settings::default();

            settings.panel.edge = edge;
            settings.panel.buttons = buttons;

            match place_for(&settings) {
                Place::Panel { thickness, .. } => thickness,
                _ => 0,
            }
        };

        assert_eq!(thickness(Edge::Bottom, Buttons::Names), 48);
        assert_eq!(thickness(Edge::Left, Buttons::Icons), 48);
        assert_eq!(thickness(Edge::Left, Buttons::Names), 48);
    }

    #[test]
    fn a_page_is_gone_to_and_back_from_and_escape_leaves_a_password_first() {
        let mut panel = Panel::new(Settings::default(), Crew::default(), None, None, None);
        let mut desk = Desk::default();
        let turn_to = |page| Message::Quick(quick::Asked::Go(page));

        panel.leaf_turned(quick::NAME, true, &mut desk);
        panel.update(turn_to(super::Page::Wifi), &mut desk);

        assert_eq!(panel.page(), "wifi");
        assert!(panel.backs_out(quick::NAME).is_none());

        let cabin = Nearby::unknown("Cabin", 80, Lock::Password);

        panel.update(
            Message::Network(network::Asked::Join(Box::new(cabin))),
            &mut desk,
        );

        let left = panel.backs_out(quick::NAME).unwrap();

        panel.update(left, &mut desk);

        assert!(panel.backs_out(quick::NAME).is_none());
        assert_eq!(panel.page(), "wifi");

        panel.update(turn_to(super::Page::Home), &mut desk);

        assert_eq!(panel.page(), "home");

        panel.update(turn_to(super::Page::Power), &mut desk);
        panel.leaf_turned(quick::NAME, false, &mut desk);

        assert_eq!(panel.page(), "home");
    }

    #[test]
    fn a_panel_without_signs_refuses_a_bluetooth_question_and_closing_the_leaf_refuses_too() {
        let mut settings = Settings::default();

        settings.panel.parts.retain(|part| *part != Part::Signs);

        let mut panel = Panel::new(settings, Crew::default(), None, None, None);
        let mut desk = Desk::default();

        let mut bluetooth = Bluetooth::default();

        bluetooth.is_on = true;

        panel.update(
            Message::Bluetooth(bluetooth::Asked::Heard(Told::State(Some(
                bluetooth.clone(),
            )))),
            &mut desk,
        );

        let (question, heard) = Question::asked(Some("Phone".to_owned()), Asking::Join);

        panel.update(
            Message::Bluetooth(bluetooth::Asked::Heard(Told::Asked(question))),
            &mut desk,
        );

        assert_eq!(heard.try_recv(), Ok(Answer::No));

        let mut shown = Panel::new(Settings::default(), Crew::default(), None, None, None);

        shown.update(
            Message::Bluetooth(bluetooth::Asked::Heard(Told::State(Some(bluetooth)))),
            &mut desk,
        );

        let (question, heard) = Question::asked(Some("Phone".to_owned()), Asking::Join);

        shown.update(
            Message::Bluetooth(bluetooth::Asked::Heard(Told::Asked(question))),
            &mut desk,
        );

        assert!(shown.can_show_bluetooth());
        assert!(heard.try_recv().is_err());

        shown.quick.go(super::Page::Bluetooth);
        shown.leaf_turned(quick::NAME, true, &mut desk);

        assert!(heard.try_recv().is_err());

        shown.leaf_turned(quick::NAME, false, &mut desk);

        assert_eq!(heard.try_recv(), Ok(Answer::No));
    }
}
