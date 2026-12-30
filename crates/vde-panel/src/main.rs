mod beginning;
mod calendar;
mod crew;
mod emblems;
mod error;
mod faces;
mod hung;
mod knobs;
mod missed;
mod playing;
mod stacks;
mod start;
mod status;

use std::{collections::HashMap, process::ExitCode, rc::Rc, thread};

use jiff::ZonedDateTime;
use vde_connections::{
    bluetooth::{self, Teeth},
    network::{self, Air},
    sound,
};
use vde_core::Edge;
use vde_dates::Dates;
use vde_programs::Entry as Program;
use vde_status::{Clock, Emblems, Leaving, Mixer, Of, OfEmblems, Play, Players, Playing, Sound};
use vde_toolkit::{
    App, Choice, Desk, Element, Item, Leaf, Menus, Place, Ready, Shuffle, Sign, Text, Tile, Tone,
    config::{Buttons, Part, Settings},
    theme::Appearance,
    wayland::{Bell, Choosing, Desks, Knob, Open, OpenWindow, OpenWindows, Summons},
    widgets::{Entry, Icon},
};

use crate::{
    calendar::Calendar,
    crew::{Crew, Seat},
    emblems::Shelf,
    error::{Error, Result},
    faces::{Faces, Found, Known},
    hung::Hung,
    knobs::Turning,
    missed::Basket,
    stacks::{Belongs, Stack, put_in_order, shuffled, stacks},
    start::{Asked, Ending, Start},
    status::{News, Status},
};

const UPRIGHT_WITH_NAMES: u32 = 170;
const UPRIGHT_WITH_ICONS: u32 = 48;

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
    desks: Desks,
    sources: Option<Sources>,
    bell: Option<Bell>,
    settings: Settings,
    faces: Option<Faces>,
    status: Status,
    start: Start,
    air: Air,
    teeth: Teeth,
    basket: Basket,
    shelf: Shelf,
    players: Option<Players>,
    playing: Vec<Playing>,
    calendar: Calendar,
    turning: Turning,
    hung: Hung,
}

#[derive(Clone, Debug)]
enum Message {
    Told(ZonedDateTime),
    ScreenCame,
    Open(Open),
    Pressed(OpenWindow),
    Close(Vec<OpenWindow>),
    Maximize(OpenWindow),
    Minimize(OpenWindow),
    Show(u32),
    Send(Vec<OpenWindow>, Option<u32>),
    Begin(Box<Program>),
    Pin(String, bool),
    Shuffled(String, usize, Shuffle),
    PinToTheMenu(String, bool),
    Start(Asked),
    End(Ending),
    Lock,
    StopTheFilms,
    OpenTheMenu,
    Failed(String),
    Found(Found),
    Heard(News),
    Network(network::Asked),
    Bluetooth(bluetooth::Asked),
    Missed(missed::Asked),
    Quiet(bool),
    TurnTheCalendar(i32),
    Knob(Knob),
    Run(String),
    Strike(usize),
    Sound(sound::Asked),
    Playing(Vec<Playing>),
    Play(String, Play),
    Emblems(OfEmblems),
    Emblem(emblems::Asked),
    Turned(i32),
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
        "Panel".to_owned()
    }

    fn place(&self) -> Place {
        place_for(&self.settings)
    }

    fn screen(&self) -> Option<String> {
        self.settings.panel.screen.clone()
    }

    fn settled(&mut self, settings: &Settings, desk: &mut Desk<Message>) {
        if place_for(settings) != self.place()
            || settings.panel.screen != self.settings.panel.screen
            || settings.panel.is_everywhere != self.settings.panel.is_everywhere
        {
            desk.close();
        }

        self.dates = Dates::of_the_person(settings.time.hours);

        if self.faces.is_none()
            || settings.appearance != self.settings.appearance
            || settings.icons != self.settings.icons
        {
            let post = desk.post();
            let is_dark = settings.appearance == Appearance::Dark;

            self.faces = Some(Faces::found_by(
                settings.icons.theme.clone(),
                is_dark,
                move |found| post.send(Message::Found(found)),
            ));

            if let Some(faces) = &self.faces {
                faces.look_for_all();
            }
        }

        if settings.panel.pinned != self.settings.panel.pinned {
            self.order.clear();
        }

        self.settings = settings.clone();
        self.look_for_faces();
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
        self.teeth.watch(&desk.post());
        self.basket.watch(&desk.post());

        let of_players = desk.post();

        self.players = Some(Players::watched(move |playing| {
            of_players.send(Message::Playing(playing))
        }));
        windows.tell(move |open| of_windows.send(Message::Open(open)));

        if self.seat.as_ref().is_some_and(Seat::is_the_first) {
            beginning::begin_once();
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

        let of_ends = desk.post();

        Leaving::possible(move |ends| {
            of_ends.send(Message::Start(Asked::CanEnd(ends)));
        });
    }

    fn leaf(&self, name: &str) -> Option<Leaf<Message>> {
        match name {
            start::NAME => Some(self.start.leaf(&self.settings)),
            bluetooth::NAME => Some(self.teeth.leaf()),
            calendar::NAME => Some(self.calendar.leaf(ZonedDateTime::now().date(), self.dates)),
            missed::NAME => Some(self.basket.leaf(
                self.is_quiet(),
                &ZonedDateTime::now(),
                &self.dates,
            )),
            network::NAME => Some(self.air.leaf(self.status.network())),
            sound::NAME => Some(sound::leaf(
                self.status.sound(),
                |player| {
                    self.faces
                        .as_ref()?
                        .of(player.icon.as_deref()?)?
                        .picture
                        .clone()
                },
                self.playing
                    .iter()
                    .map(|playing| playing::card(playing, self.faces.as_ref()))
                    .collect(),
            )),
            _ => None,
        }
    }

    fn leaf_turned(&mut self, name: &'static str, is_open: bool, desk: &mut Desk<Message>) {
        match name {
            network::NAME if is_open => self.air.begin(&desk.post()),
            network::NAME => self.air.end(),
            bluetooth::NAME => self.teeth.turned(is_open),
            missed::NAME => self.basket.turned(is_open),
            calendar::NAME => self.calendar.come_back(),
            _ => {}
        }

        if name == start::NAME {
            self.start.begin();

            if let Some(faces) = self.faces.as_ref().filter(|_| is_open) {
                faces.look_for_all();
            }
        }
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
            Message::Told(now) => self.now = now,
            Message::ScreenCame => desk.close(),
            Message::Open(open) => {
                self.open = open.windows;
                self.kept_lit_by = open.kept_lit_by;
                self.films = open.films;
                self.desks = open.desks;

                if let Some(menu) = open.menu
                    && self.on.as_ref().is_none_or(|on| *on == menu.screen)
                {
                    desk.offer_at(menu_of_a_window(&menu.of, self.desks.count), menu.at);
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
                self.say_what_was_turned();
                self.look_for_faces();
            }

            Message::Bluetooth(asked) => self.teeth.take(asked),
            Message::Missed(asked) => self.basket.take(asked),
            Message::TurnTheCalendar(months) => self.calendar.turn(months),
            Message::Quiet(is_quiet) => {
                self.change(|settings| settings.notifications.is_quiet = is_quiet, desk);
            }

            Message::Knob(knob) => self.turn(knob),
            Message::Run(command) => self.run(&command, desk),
            Message::Strike(place) => self.strike(place, desk),
            Message::Network(asked) => self.air.take(asked, &desk.post()),
            Message::Sound(asked) => self.mix(|mixer| asked.of(mixer)),
            Message::Turned(down) => self.status.turn_the_sound(down),
            Message::OpenTheMenu => desk.raise(start::NAME),
            Message::Failed(why) => self.warn(why, desk),
            Message::Begin(program) => self.begin_the(&program, desk),

            Message::Start(Asked::First) => {
                if let Some(program) = self.start.first() {
                    self.begin_the(&program, desk);
                }
            }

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
            desks: Desks::default(),
            bell: sources.as_ref().map(|sources| sources.windows.bell()),
            faces: None,
            settings,
            sources,
            status: Status::default(),
            start: Start::default(),
            air: Air::default(),
            teeth: Teeth::default(),
            basket: Basket::default(),
            shelf: Shelf::of(emblems),
            players: None,
            playing: Vec::new(),
            calendar: Calendar::default(),
            turning: Turning::default(),
            hung: Hung::default(),
        }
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
                    .chain(self.playing.iter().filter_map(playing::cover_of)),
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
        let done = Settings::load().and_then(|mut settings| {
            change(&mut settings);
            settings.save()?;
            Ok(settings)
        });

        match done {
            Ok(settings) => self.settings = settings,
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
        let own = vde_programs::own(command);
        let done = match &own {
            Some(program) => vde_programs::start(program, &environment),
            None => vde_programs::run(command, &environment),
        };

        if let Err(error) = done {
            self.warn(error.to_string(), desk);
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
        match vde_programs::start(program, &vde_toolkit::said_to_a_new_program()) {
            Ok(()) => desk.leave_the_leaf(),
            Err(error) => self.warn(error.to_string(), desk),
        }
    }

    const fn is_quiet(&self) -> bool {
        self.settings.notifications.is_quiet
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
                let start = Element::icon(Icon::Start, None).raises(start::NAME);

                vec![whole(start.told("Programs"))]
            }

            Part::Desks => self.pager(),
            Part::Windows => self.buttons(),
            Part::Space => vec![Element::Spread],

            Part::Signs => {
                const BESIDE_ONE_ANOTHER: usize = 5;

                let of_programs = self
                    .shelf
                    .signs(|drawing| self.faces.as_ref()?.drawn(drawing))
                    .into_iter()
                    .map(whole);
                let signs = self
                    .status
                    .signs(
                        [self.what_is_filmed(), self.what_keeps_the_screens_lit()],
                        self.teeth.sign(),
                        self.basket.sign(self.is_quiet()),
                        is_narrow,
                    )
                    .into_iter()
                    .map(whole);

                if is_upright && !is_narrow {
                    let of_programs: Vec<Element<Message>> = of_programs.collect();

                    of_programs
                        .chunks(BESIDE_ONE_ANOTHER)
                        .map(<[_]>::to_vec)
                        .chain([signs.collect()])
                        .map(Element::row)
                        .collect()
                } else {
                    of_programs.chain(signs).collect()
                }
            }

            Part::Day if is_narrow => Vec::new(),
            Part::Day => {
                vec![
                    Element::toned(self.dates.day_in_short(self.now.date()), Tone::Faint)
                        .raises(calendar::NAME),
                ]
            }

            Part::Time => {
                let time = Element::Text(Text {
                    text: self.dates.time(self.now.time()),
                    size: if is_narrow {
                        vde_toolkit::widgets::Size::Small
                    } else {
                        vde_toolkit::widgets::Size::Plain
                    },
                    ..Text::default()
                });
                let time = time.raises(calendar::NAME);

                vec![whole(time.told(self.dates.date(self.now.date())))]
            }
        }
    }

    fn pager(&self) -> Vec<Element<Message>> {
        const BESIDE_ONE_ANOTHER: usize = 2;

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

        let rows = choices
            .chunks(BESIDE_ONE_ANOTHER)
            .zip(0..)
            .map(|(row, place)| {
                let is_in_it = chosen / BESIDE_ONE_ANOTHER == place;
                let chosen = is_in_it.then_some(chosen % BESIDE_ONE_ANOTHER);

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
            let button = self.button_of(stack);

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

        (self.films > 0).then(|| {
            (
                sign,
                "A program sees your screen. A click stops it".to_owned(),
            )
        })
    }

    fn what_keeps_the_screens_lit(&self) -> Option<(Sign<Message>, String)> {
        let program = self.kept_lit_by.as_deref()?;
        let known = self.faces.as_ref().and_then(|faces| faces.of(program));
        let name = known.and_then(Known::name).unwrap_or(program);
        let sign = Sign {
            tone: Tone::Faint,
            ..Sign::of(Icon::Sun)
        };

        Some((sign, format!("{name} keeps the screens lit")))
    }

    fn shows_names(&self) -> bool {
        self.settings.panel.buttons == Buttons::Names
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
                picture: known.picture,
                side: (self.settings.panel.thick().max(least_of(&self.settings)) - AROUND) as f32,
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
            picture: known.picture,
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

const fn entry(icon: Icon, text: String, means: Message) -> Entry<Message> {
    Entry {
        means,
        icon,
        text,
        about: String::new(),
        chords: Vec::new(),
        marked: None,
    }
}

fn menu_of_a_window(window: &OpenWindow, desks: u32) -> Vec<Vec<Entry<Message>>> {
    let sizes = vec![
        entry(
            Icon::Minimize,
            "Minimize".to_owned(),
            Message::Minimize(window.clone()),
        ),
        maximize(window),
    ];
    let windows = vec![window.clone()];
    let close = vec![entry(
        Icon::Close,
        "Close".to_owned(),
        Message::Close(windows.clone()),
    )];

    [sizes, places(&windows, desks), close].into()
}

fn maximize(window: &OpenWindow) -> Entry<Message> {
    let (icon, text) = if window.is_maximized {
        (Icon::Restore, "As it was")
    } else {
        (Icon::Maximize, "Maximize")
    };

    entry(icon, text.to_owned(), Message::Maximize(window.clone()))
}

fn places(windows: &[OpenWindow], desks: u32) -> Vec<Entry<Message>> {
    let on = windows.first().and_then(|window| window.desk);

    (1..=desks)
        .filter(|desk| Some(*desk) != on)
        .map(|desk| (format!("To desktop {desk}"), Some(desk)))
        .chain(on.map(|_| ("To all desktops".to_owned(), None)))
        .filter(|_| desks > 1 && !windows.is_empty())
        .map(|(text, desk)| entry(Icon::Arrow, text, Message::Send(windows.to_vec(), desk)))
        .collect()
}

fn menu_of(stack: Stack<OpenWindow>, program: Option<Program>, desks: u32) -> Menus<Message> {
    Rc::new(move || {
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
            .chain(match stack.windows.as_slice() {
                [window] => Some(maximize(window)),
                _ => None,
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
                Message::Begin(Box::new(program.clone())),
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
            let text = match stack.windows.as_slice() {
                [window] if window.is_hung => "End it",
                [_] => "Close",
                _ => "Close all",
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
            places(&stack.windows, desks),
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
