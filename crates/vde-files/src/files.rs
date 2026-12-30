use std::{
    collections::HashMap,
    env,
    ffi::OsString,
    path::{Component, Path, PathBuf},
    rc::Rc,
    sync::Arc,
    thread,
    time::Instant,
};

use vde_core::{Chord, Key, Modifiers, Picture, Size};
use vde_dates::Dates;
use vde_programs::{Dress, FOLDER, Mimes, Openers};
use vde_shares::Address;
use vde_toolkit::{
    App, Command, Desk, Dialog, Element, Leaf, Pick, TabAsked,
    config::{self, Arranged, Lock, Settings, Sorted},
    theme::Appearance,
    wayland,
    widgets::{Icon, Pane, Question, Tab, TabId, Tabs},
};
use vde_work::{Folder, Trouble, Watch, Why, title_of};

use crate::{
    admin::{Admin, Asking, Pending},
    choosing::{self, Choice, Chooser},
    counts::{Count, Counted, Counts},
    doing::{Deed, Doing, Naming},
    error::Error,
    pictures::{Pictures, Wanted},
    places::Places,
    plugged::{Plug, Plugged},
    properties,
    seen::{Seen, Step},
    shares::{Net, Shares},
    view,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arranging {
    By(Sorted),
    Falling(bool),
    FoldersFirst(bool),
    Hidden(bool),
    Previews(bool),
    As(Arranged),
    IconSize(u32),
}

#[derive(Clone, Debug)]
pub enum Message {
    Go(PathBuf),
    GoInATab(PathBuf),
    Step(Step),
    Up,
    Read(TabId, u64, Arc<Result<Folder, Trouble>>),
    Changed(PathBuf),
    Counted(Counted, Option<Count>),
    Drawn(Wanted, Option<Picture>),
    Programs(Arc<Openers>),
    Picked(Pick),
    Open(Vec<PathBuf>),
    ChooseAProgram(Vec<PathBuf>),
    OpenWith(String, Vec<PathBuf>),
    MakeItUsual(bool),
    Arrange(Arranging),
    TypeAPath,
    Typed(String),
    GoToWhatIsTyped,
    Seek(String),
    StopTyping,
    Keep(PathBuf, bool),
    CopyThePaths(Vec<PathBuf>),
    Do(Deed),
    Plug(Plug),
    Net(Net),
    Admin(Asking),
    Choose(Choice),
    Raise(&'static str),
    NewTab,
    CloseTheTab,
    NextTab,
    PreviousTab,
}

#[derive(Clone, Debug, Default)]
pub struct Opening {
    pub kind: String,
    pub files: Vec<PathBuf>,
    pub is_usual: bool,
}

pub struct Files {
    pub tabs: Tabs,
    pub seen: HashMap<TabId, Seen>,
    pub by: config::Files,
    pub text: f32,
    pub dates: Dates,
    pub mimes: Arc<Mimes>,
    pub openers: Arc<Openers>,
    pub usual_kept_in: Option<PathBuf>,
    pub pictures: Rc<Pictures>,
    pub counts: Rc<Counts>,
    pub places: Rc<Places>,
    pub typed: Option<String>,
    pub opening: Opening,
    pub doing: Doing,
    pub plugged: Plugged,
    pub shares: Shares,
    pub admin: Admin,
    pub chooser: Option<Chooser>,
    chooses: Vec<OsString>,
    tells_about: Option<Vec<PathBuf>>,
    watch: Option<Watch>,
    asked: u64,
}

impl Files {
    pub fn new(path: PathBuf) -> Self {
        if path.is_file() {
            Self::showing(&[path], false)
        } else {
            Self::at(path)
        }
    }

    pub fn showing(paths: &[PathBuf], tells_about: bool) -> Self {
        let folder = paths.first().and_then(|path| path.parent());

        Self {
            chooses: paths
                .iter()
                .filter_map(|path| path.file_name().map(Into::into))
                .collect(),
            tells_about: tells_about.then(|| paths.to_vec()),
            ..Self::at(folder.map_or_else(|| PathBuf::from("/"), Into::into))
        }
    }

    fn at(path: PathBuf) -> Self {
        let tabs = Tabs::with(tab_of(&path));

        Self {
            seen: HashMap::from([(tabs.focused().id, Seen::at(path))]),
            tabs,
            by: config::Files::default(),
            text: 1.0,
            dates: Dates::default(),
            mimes: Arc::new(Mimes::load()),
            openers: Arc::default(),
            usual_kept_in: None,
            pictures: Rc::default(),
            counts: Rc::default(),
            places: Rc::default(),
            typed: None,
            opening: Opening::default(),
            doing: Doing::default(),
            plugged: Plugged::default(),
            shares: Shares::default(),
            admin: Admin::default(),
            chooser: None,
            chooses: Vec::new(),
            tells_about: None,
            watch: None,
            asked: 0,
        }
    }

    pub fn shown(&self) -> &Seen {
        &self.seen[&self.tabs.focused().id]
    }

    pub fn shown_mut(&mut self) -> &mut Seen {
        self.seen
            .get_mut(&self.tabs.focused().id)
            .expect("every tab shows a folder")
    }

    pub fn go(&mut self, path: PathBuf, desk: &Desk<Message>) {
        self.typed = None;
        self.asked += 1;

        let number = self.asked;

        self.shown_mut().ask(path, Step::Onward, number);
        self.read(self.tabs.focused().id, desk);
    }

    pub fn step(&mut self, tab: TabId, step: Step, desk: &Desk<Message>) {
        self.asked += 1;

        let number = self.asked;
        let is_asked = self
            .seen
            .get_mut(&tab)
            .is_some_and(|seen| seen.step(step, number));

        if is_asked {
            self.read(tab, desk);
        }
    }

    fn read(&self, tab: TabId, desk: &Desk<Message>) {
        let Some(asked) = self.seen.get(&tab).and_then(|seen| seen.asked.clone()) else {
            return;
        };
        let (mimes, post) = (Arc::clone(&self.mimes), desk.post());

        thread::spawn(move || {
            let read = Folder::read(asked.path, &mimes).map_err(Trouble::from);

            post.send(Message::Read(tab, asked.number, Arc::new(read)))
        });
    }

    pub fn take(
        &mut self,
        tab: TabId,
        number: u64,
        read: &Result<Folder, Trouble>,
        desk: &mut Desk<Message>,
    ) {
        let Some(seen) = self.seen.get_mut(&tab) else {
            return;
        };

        if seen
            .asked
            .as_ref()
            .is_none_or(|asked| asked.number != number)
        {
            return;
        }

        match read {
            Ok(folder) => {
                let is_another = seen.path() != folder.path;

                if is_another {
                    self.pictures.forget_what_waits();
                }

                seen.take(folder.clone(), &self.by);

                let title = seen.title();

                if let Some(tab) = self.tabs.tab_mut(tab) {
                    tab.rename(&title);
                }

                self.watch_what_is_shown();
                self.plugged.measure(desk);

                if let Some(paths) = self.tells_about.take() {
                    self.update(Message::Do(Deed::TellAbout(paths)), desk);
                }
            }

            Err(trouble) => {
                let asked = seen
                    .asked
                    .clone()
                    .filter(|asked| trouble.why == Why::Denied && !self.shares.hold(&asked.path));

                match (asked, self.admin.helper()) {
                    (Some(asked), Some(helper)) => helper.read(number, asked.path),

                    (Some(asked), None) => {
                        seen.asked = None;
                        self.offer_an_administrator(Pending::Look(tab, asked.path), desk);
                    }

                    (None, _) => {
                        seen.asked = None;
                        desk.say(trouble.told.clone());
                    }
                }
            }
        }
    }

    pub fn watch_what_is_shown(&self) {
        if let Some(watch) = &self.watch {
            let paths: Vec<PathBuf> = self
                .seen
                .values()
                .map(|seen| seen.path().to_path_buf())
                .collect();

            watch.look_at(&paths);
        }
    }

    fn read_again(&mut self, folder: &Path, desk: &Desk<Message>) {
        let tabs: Vec<TabId> = self
            .seen
            .iter()
            .filter(|(_, seen)| seen.path() == folder && seen.asked.is_none())
            .map(|(tab, _)| *tab)
            .collect();

        for tab in tabs {
            self.step(tab, Step::Again, desk);
        }
    }

    fn open_in_a_tab(&mut self, path: PathBuf, desk: &Desk<Message>) {
        if self.chooser.is_some() {
            self.go(path, desk);
            return;
        }

        self.typed = None;
        self.asked += 1;

        let mut seen = Seen::at(path.clone());

        seen.ask(path.clone(), Step::Again, self.asked);

        let tab = self.tabs.open_beside_the_focused(tab_of(&path));

        self.seen.insert(tab, seen);
        self.read(tab, desk);
    }

    fn close(&mut self, tab: TabId, desk: &mut Desk<Message>) {
        if self.tabs.open().len() == 1 || self.chooser.is_some() {
            self.leave(desk);
            return;
        }

        self.tabs.close(tab);
        self.seen.remove(&tab);
        self.watch_what_is_shown();
    }

    fn pick(&mut self, pick: Pick, desk: &mut Desk<Message>) {
        let several = self.shown().listing.chosen.count() > 1;

        match pick {
            Pick::Out => self.go_up(desk),

            Pick::Open(at) if several && self.shown().listing.chosen.holds(at) => {
                self.open(self.shown().listing.chosen_paths(), desk);
            }

            Pick::Open(_) | Pick::OpenElsewhere(_) => {
                self.shown_mut().pick(&pick, Instant::now());

                let paths = self.shown().listing.chosen_paths();

                match paths.as_slice() {
                    [path]
                        if self.kind_of(path) == FOLDER
                            && matches!(pick, Pick::OpenElsewhere(_)) =>
                    {
                        self.open_in_a_tab(path.clone(), desk);
                    }

                    _ => self.open(paths, desk),
                }
            }

            pick => self.shown_mut().pick(&pick, Instant::now()),
        }

        self.takes_a_choice_from_the_list();
    }

    fn go_up(&mut self, desk: &Desk<Message>) {
        if let Some(above) = self.shown().path().parent().map(Path::to_path_buf) {
            self.go(above, desk);
        }
    }

    pub fn kind_of(&self, path: &Path) -> String {
        self.shown().listing.kind_of(path, &self.mimes)
    }

    fn open(&mut self, paths: Vec<PathBuf>, desk: &mut Desk<Message>) {
        const MOST_AT_ONCE: usize = 12;

        if let [path] = paths.as_slice()
            && self.kind_of(path) == FOLDER
        {
            self.go(path.clone(), desk);
            return;
        }

        if self.chooser.is_some() {
            self.choose(Choice::Accept, desk);
            return;
        }

        if paths.len() > MOST_AT_ONCE {
            let asked = format!("Open {} things at once?", paths.len());

            desk.ask(Question::new(
                asked,
                String::new(),
                "Open them",
                Message::Open(paths),
            ));
            return;
        }

        self.open_now(paths, desk);
    }

    fn open_now(&mut self, paths: Vec<PathBuf>, desk: &mut Desk<Message>) {
        let mut together: Vec<(String, Vec<PathBuf>)> = Vec::new();
        let mut unknown = Vec::new();

        for path in paths {
            let kind = self.kind_of(&path);

            if kind == FOLDER {
                self.open_in_a_tab(path, desk);
                continue;
            }

            let program = self
                .openers
                .of(&kind, &self.mimes)
                .first()
                .map(|program| program.id.clone());

            match program {
                None => unknown.push(path),
                Some(id) => match together.iter_mut().find(|(known, _)| *known == id) {
                    Some((_, files)) => files.push(path),
                    None => together.push((id, vec![path])),
                },
            }
        }

        for (id, files) in together {
            self.start(&id, &files, desk);
        }

        if !unknown.is_empty() {
            self.choose_a_program(unknown, desk);
        }
    }

    fn choose_a_program(&mut self, files: Vec<PathBuf>, desk: &mut Desk<Message>) {
        if let Some(first) = files.first() {
            self.opening = Opening {
                kind: self.kind_of(first),
                files,
                is_usual: false,
            };
            desk.raise(view::OPENING);
        }
    }

    fn start(&self, id: &str, files: &[PathBuf], desk: &mut Desk<Message>) {
        let program = self
            .openers
            .programs()
            .iter()
            .find(|program| program.id == id);

        if let Some(program) = program
            && let Err(error) =
                vde_programs::open(program, files, &vde_toolkit::said_to_a_new_program())
        {
            desk.say(told(&error));
        }
    }

    pub fn make_usual(&mut self, kind: &str, id: &str, desk: &mut Desk<Message>) {
        let openers = Arc::make_mut(&mut self.openers);
        let kept = match &self.usual_kept_in {
            Some(path) => openers.make_usual_in(path, &[kind], id),
            None => openers.make_usual(kind, id),
        };

        if let Err(error) = kept {
            desk.say(told(&error));
        }
    }

    fn open_with(&mut self, id: &str, files: &[PathBuf], desk: &mut Desk<Message>) {
        if self.opening.is_usual && self.opening.files == files {
            let kind = self.opening.kind.clone();

            self.make_usual(&kind, id, desk);
        }

        desk.leave_the_leaf();
        self.start(id, files, desk);
    }

    fn arrange(&mut self, arranging: Arranging, desk: &mut Desk<Message>) {
        match arranging {
            Arranging::By(sorted) => {
                self.by.is_falling = self.by.sorted == sorted && !self.by.is_falling;
                self.by.sorted = sorted;
            }

            Arranging::Falling(is_falling) => self.by.is_falling = is_falling,
            Arranging::FoldersFirst(puts) => self.by.puts_folders_first = puts,
            Arranging::Hidden(shows) => self.by.shows_hidden = shows,
            Arranging::Previews(shows) => self.by.shows_previews = shows,
            Arranging::As(arranged) => self.by.arranged = arranged,

            Arranging::IconSize(size) => {
                self.by.icon_size = size.clamp(config::Files::SMALLEST, config::Files::LARGEST);
            }
        }

        for seen in self.seen.values_mut() {
            seen.arrange(&self.by);
        }

        if !matches!(arranging, Arranging::IconSize(_)) {
            self.save(desk);
        }
    }

    fn save(&self, desk: &mut Desk<Message>) {
        if cfg!(test) {
            return;
        }

        let kept = Lock::on_settings().and_then(|lock| keep_files(&lock, &self.by));

        if let Err(error) = kept {
            desk.say(told(&error));
        }
    }

    fn go_to_what_is_typed(&mut self, desk: &mut Desk<Message>) {
        let Some(typed) = self.typed.take() else {
            return;
        };
        let typed = typed.trim();

        if let Some(address) = Address::read(typed) {
            self.go_about_the_net(Net::Visit(address), desk);
            return;
        }

        let home = env::home_dir().unwrap_or_default();
        let path = if let Some(path) = vde_core::path_of(typed) {
            path
        } else if typed == "~" {
            home
        } else if let Some(below) = typed.strip_prefix("~/") {
            home.join(below)
        } else {
            self.shown().path().join(typed)
        };
        let path = tidied(&path);

        if !path.is_file() {
            self.go(path, desk);
        } else if let Some(folder) = path.parent() {
            self.go(folder.to_path_buf(), desk);

            if let Some(name) = path.file_name() {
                self.shown_mut().choose_once_read(vec![name.to_owned()]);
            }
        }
    }

    fn seek(&mut self, sought: Option<String>) {
        let by = self.by.clone();
        let seen = self.shown_mut();

        seen.sought = sought;
        seen.arrange(&by);
    }

    fn keep(&mut self, path: &Path, is_kept: bool, desk: &mut Desk<Message>) {
        if let Err(source) = Rc::make_mut(&mut self.places).keep(path, is_kept) {
            desk.say(told(&Error::NotKept { source }));
        }
    }

    fn commands_that_do(&self) -> Vec<Command<Message>> {
        let control = |key| Chord::new(Modifiers::CONTROL, key);
        let does = |icon, name: &str, deed| Command::new(icon, name, Message::Do(deed));

        let mut commands = vec![
            does(Icon::Plus, "New folder", Deed::Name(Naming::AFolder)).on(Chord::new(
                Modifiers::CONTROL | Modifiers::SHIFT,
                Key::Letter('n'),
            )),
            does(Icon::File, "New file", Deed::Name(Naming::AFile)),
            does(Icon::Paste, "Paste", Deed::Paste).on(control(Key::Letter('v'))),
            does(Icon::Undo, "Undo", Deed::Undo).on(control(Key::Letter('z'))),
        ];

        commands.push(if self.admin.helper().is_some() {
            Command::new(
                Icon::Lock,
                "Stop being the administrator",
                Message::Admin(Asking::Stop),
            )
        } else {
            Command::new(
                Icon::Lock,
                "Be the administrator",
                Message::Admin(Asking::Begin(None)),
            )
        });

        if self.is_in_the_bin() {
            commands.push(does(Icon::Trash, "Empty the bin", Deed::EmptyTheBin));
        }

        let chosen = self.shown().listing.chosen_paths();
        let told_about = if chosen.is_empty() {
            vec![self.shown().path().to_path_buf()]
        } else {
            chosen.clone()
        };

        commands.push(
            does(Icon::Look, "Properties", Deed::TellAbout(told_about))
                .on(Chord::new(Modifiers::ALT, Key::Enter)),
        );

        if chosen.is_empty() {
            return commands;
        }

        if let [path] = chosen.as_slice() {
            commands.push(
                does(
                    Icon::Pencil,
                    "Give it another name",
                    Deed::Name(Naming::Anew(path.clone())),
                )
                .on(Chord::new(Modifiers::NONE, Key::Function(2))),
            );
        }

        commands.extend([
            does(Icon::Copy, "Copy", Deed::Take(false)).on(control(Key::Letter('c'))),
            does(Icon::Scissors, "Cut", Deed::Take(true)).on(control(Key::Letter('x'))),
            does(Icon::Trash, "Move to the bin", Deed::ThrowAway)
                .on(Chord::new(Modifiers::NONE, Key::Delete)),
            does(Icon::Trash, "Delete for good", Deed::Delete)
                .on(Chord::new(Modifiers::SHIFT, Key::Delete)),
        ]);
        commands
    }

    fn is_typing(&self) -> bool {
        self.typed.is_some() || self.shown().sought.is_some()
    }
}

impl App for Files {
    type Message = Message;

    fn title(&self) -> String {
        self.chooser.as_ref().map_or_else(
            || self.shown().path().display().to_string(),
            |chooser| chooser.title().to_owned(),
        )
    }

    fn page(&self) -> String {
        format!(
            "{:?} {}",
            self.tabs.focused().id,
            self.shown().path().display()
        )
    }

    fn parent(&self) -> Option<String> {
        self.chooser.as_ref()?.asked.parent.clone()
    }

    fn size(&self) -> Size {
        if self.chooser.is_some() {
            return Size {
                width: 940,
                height: 620,
            };
        }

        Size {
            width: 1100,
            height: 720,
        }
    }

    fn least_size(&self) -> Size {
        Size {
            width: 480,
            height: 300,
        }
    }

    fn icon(&self) -> Option<Picture> {
        const NAME: &str = "folder";
        const SIDE: u32 = 64;

        self.pictures.of(Wanted::Icon {
            name: NAME.to_owned(),
            side: SIDE,
        })
    }

    fn begin(&mut self, desk: &mut Desk<Message>) {
        let (drawn, changed, programs) = (desk.post(), desk.post(), desk.post());
        let counted = desk.post();

        self.pictures = Rc::new(Pictures::drawn_by(&self.mimes, move |wanted, picture| {
            drawn.send(Message::Drawn(wanted, picture))
        }));
        self.counts = Rc::new(Counts::made_by(move |what, count| {
            counted.send(Message::Counted(what, count))
        }));
        self.watch = Watch::new(move |folder| changed.send(Message::Changed(folder)));
        self.places = Rc::new(Places::here());
        self.plugged = Plugged::watched(desk);
        self.shares = Shares::watched(desk);

        thread::spawn(move || programs.send(Message::Programs(Arc::new(Openers::load()))));
        self.step(self.tabs.focused().id, Step::Again, desk);

        let chooses = std::mem::take(&mut self.chooses);

        if !chooses.is_empty() {
            self.shown_mut().choose_once_read(chooses);
        }
    }

    fn settled(&mut self, settings: &Settings, _desk: &mut Desk<Message>) {
        self.pictures.dress(Dress {
            theme: settings.icons.theme.clone(),
            folders: settings.folders(),
            is_on_dark: settings.appearance == Appearance::Dark,
        });
        self.text = settings.text.share() as f32;
        self.dates = Dates::of_the_person(settings.time.hours);

        if self.by != settings.files {
            self.by = settings.files.clone();

            for seen in self.seen.values_mut() {
                seen.arrange(&self.by);
            }
        }
    }

    fn view(&self) -> Element<Message> {
        view::of(self)
    }

    fn dialog(&self) -> Option<Dialog<Message>> {
        properties::dialog(self)
    }

    fn leaf(&self, name: &str) -> Option<Leaf<Message>> {
        match name {
            view::ARRANGING => Some(view::arranging(self)),
            choosing::SORTS => choosing::sorts(self),
            choosing::ASKED => choosing::asked(self),
            view::OPENING => Some(view::opening(self)),
            view::NAMING => view::naming(self),
            view::CLASHING => view::clashing(self),
            view::UNLOCKING => view::unlocking(self),
            view::VISITING => view::visiting(self),
            view::TROUBLES => Some(view::troubles(self)),
            _ => None,
        }
    }

    fn leaf_turned(&mut self, name: &'static str, is_open: bool, desk: &mut Desk<Message>) {
        match name {
            _ if is_open => {}
            view::ARRANGING => self.save(desk),
            view::NAMING => self.doing.naming = None,
            view::CLASHING => self.doing.clashing = None,
            view::UNLOCKING => self.plugged.close_the_lock(),
            view::VISITING => self.shares.close_the_door(),
            _ => {}
        }
    }

    fn pasted(&mut self, files: wayland::Files, desk: &mut Desk<Message>) {
        self.bring(files, desk);
    }

    fn asked_to_close(&mut self, desk: &mut Desk<Message>) {
        self.leave(desk);
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Go(path) => self.go(path, desk),
            Message::GoInATab(path) => self.open_in_a_tab(path, desk),
            Message::Step(step) => self.step(self.tabs.focused().id, step, desk),
            Message::Up => self.go_up(desk),
            Message::Read(tab, number, read) => self.take(tab, number, &read, desk),
            Message::Changed(folder) => self.read_again(&folder, desk),
            Message::Counted(what, count) => self.counts.learn(what, count),
            Message::Drawn(wanted, picture) => self.pictures.learn(wanted, picture),
            Message::Programs(openers) => self.openers = openers,
            Message::Picked(pick) => self.pick(pick, desk),
            Message::Open(paths) => self.open_now(paths, desk),
            Message::ChooseAProgram(files) => self.choose_a_program(files, desk),
            Message::OpenWith(id, files) => self.open_with(&id, &files, desk),
            Message::MakeItUsual(is_usual) => self.opening.is_usual = is_usual,
            Message::Arrange(arranging) => self.arrange(arranging, desk),
            Message::Typed(typed) => self.typed = Some(typed),
            Message::GoToWhatIsTyped => self.go_to_what_is_typed(desk),
            Message::Seek(sought) => self.seek(Some(sought)),
            Message::Keep(path, is_kept) => self.keep(&path, is_kept, desk),
            Message::Plug(plug) => self.plug(plug, desk),
            Message::Net(net) => self.go_about_the_net(net, desk),
            Message::Admin(asking) => self.administer(asking, desk),
            Message::Choose(choice) => self.choose(choice, desk),

            Message::NewTab | Message::NextTab | Message::PreviousTab if self.chooser.is_some() => {
            }

            Message::Do(deed) => self.does(deed, desk),
            Message::Raise(leaf) => desk.raise(leaf),
            Message::NewTab => self.open_in_a_tab(self.shown().path().to_path_buf(), desk),
            Message::CloseTheTab => self.close(self.tabs.focused().id, desk),
            Message::NextTab => self.tabs.focus_the_next(),
            Message::PreviousTab => self.tabs.focus_the_previous(),

            Message::TypeAPath => {
                self.seek(None);

                let path = self.shown().path().display().to_string();

                self.typed = Some(if path.ends_with('/') {
                    path
                } else {
                    format!("{path}/")
                });
            }

            Message::StopTyping => {
                self.typed = None;
                self.seek(None);
            }

            Message::CopyThePaths(paths) => {
                let lines: Vec<String> = paths
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect();

                self.doing.note_copied();
                desk.copy(lines.join("\n"));
            }
        }
    }

    fn commands(&self) -> Vec<Command<Message>> {
        const LARGER: u32 = 16;

        let control = |key| Chord::new(Modifiers::CONTROL, key);
        let alt = |key| Chord::new(Modifiers::ALT, key);
        let plain = |key| Chord::new(Modifiers::NONE, key);
        let arrange =
            |icon, name: &str, arranging| Command::new(icon, name, Message::Arrange(arranging));
        let icon = self.by.icon();

        let mut commands = vec![
            Command::new(Icon::Left, "Go back", Message::Step(Step::Back)).on(alt(Key::Left)),
            Command::new(Icon::Right, "Go forward", Message::Step(Step::Forward))
                .on(alt(Key::Right)),
            Command::new(Icon::Up, "Go to the folder above", Message::Up).on(alt(Key::Up)),
            Command::new(Icon::Pencil, "Type a path", Message::TypeAPath)
                .on(control(Key::Letter('l'))),
            Command::new(
                Icon::Network,
                "Connect to a share",
                Message::Net(Net::Connect),
            ),
            Command::new(
                Icon::Search,
                "Find in this folder",
                Message::Seek(self.shown().sought.clone().unwrap_or_default()),
            )
            .on(control(Key::Letter('f'))),
            Command::new(
                Icon::Restart,
                "Read this folder again",
                Message::Step(Step::Again),
            )
            .on(plain(Key::Function(5))),
            Command::new(Icon::Plus, "New tab", Message::NewTab).on(control(Key::Letter('t'))),
            Command::new(Icon::Close, "Close the tab", Message::CloseTheTab)
                .on(control(Key::Letter('w'))),
            Command::new(Icon::Arrow, "Next tab", Message::NextTab).on(control(Key::PageDown)),
            Command::new(Icon::Left, "Previous tab", Message::PreviousTab).on(control(Key::PageUp)),
            arrange(
                Icon::Look,
                if self.by.shows_hidden {
                    "Hide hidden files"
                } else {
                    "Show hidden files"
                },
                Arranging::Hidden(!self.by.shows_hidden),
            )
            .on(control(Key::Letter('h'))),
            arrange(Icon::Grid, "Show icons", Arranging::As(Arranged::Grid))
                .on(control(Key::Letter('1'))),
            arrange(Icon::Rows, "Show a list", Arranging::As(Arranged::List))
                .on(control(Key::Letter('2'))),
            arrange(
                Icon::Plus,
                "Larger icons",
                Arranging::IconSize(icon + LARGER),
            )
            .on(control(Key::Letter('+'))),
            arrange(
                Icon::Minus,
                "Smaller icons",
                Arranging::IconSize(icon.saturating_sub(LARGER)),
            )
            .on(control(Key::Letter('-'))),
            Command::new(
                Icon::Settings,
                "How files are shown",
                Message::Raise(view::ARRANGING),
            ),
            Command::new(
                Icon::Copy,
                "Copy the path of this folder",
                Message::CopyThePaths(vec![self.shown().path().to_path_buf()]),
            ),
        ];

        commands.extend(self.commands_that_do());

        if self.is_typing() {
            commands.push(
                Command::new(Icon::Close, "Stop typing", Message::StopTyping)
                    .on(plain(Key::Escape)),
            );
        }

        if self.chooser.is_some() {
            commands.retain(|command| {
                !matches!(
                    command.means,
                    Message::NewTab | Message::NextTab | Message::PreviousTab
                )
            });

            if !self.is_typing() {
                commands.push(
                    Command::new(
                        Icon::Close,
                        "Choose nothing",
                        Message::Choose(Choice::Cancel),
                    )
                    .on(plain(Key::Escape)),
                );
            }
        }

        commands
    }

    fn tabs(&self) -> Option<&Tabs> {
        self.chooser.is_none().then_some(&self.tabs)
    }

    fn tab_asked(&mut self, asked: TabAsked, desk: &mut Desk<Message>) {
        self.typed = None;

        match asked {
            TabAsked::Open => self.update(Message::NewTab, desk),
            TabAsked::Close(tab) => self.close(tab, desk),
            TabAsked::Move(tab, place) => self.tabs.move_to(tab, place),

            TabAsked::Focus(tab) => {
                self.tabs.focus(tab);
            }

            TabAsked::OpenTheSettings | TabAsked::LeaveTheSettings => {}
        }
    }
}

fn tab_of(path: &Path) -> Tab {
    let mut tab = Tab::of(Pane::new(String::new()));

    tab.rename(&title_of(path));
    tab
}

fn tidied(path: &Path) -> PathBuf {
    let mut tidied = PathBuf::new();

    for part in path.components() {
        if part == Component::ParentDir {
            tidied.pop();
        } else {
            tidied.push(part);
        }
    }

    tidied
}

fn keep_files(lock: &Lock, files: &config::Files) -> config::Result<()> {
    let mut settings = lock.read()?;

    if settings.files == *files {
        return Ok(());
    }

    settings.files = files.clone();
    lock.write(&settings)
}

pub fn told(error: &dyn std::error::Error) -> String {
    match error.source() {
        Some(source) => format!("{error}: {source}"),
        None => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, sync::Arc};

    use vde_toolkit::{App, Desk, Pick, TabAsked};

    use super::{Arranging, Files, Folder, Message, Trouble};

    fn settle(files: &mut Files, desk: &mut Desk<Message>) {
        let asked: Vec<_> = files
            .seen
            .iter()
            .filter_map(|(tab, seen)| Some((*tab, seen.asked.clone()?)))
            .collect();

        for (tab, asked) in asked {
            let read = Folder::read(asked.path, &files.mimes).map_err(Trouble::from);

            files.update(Message::Read(tab, asked.number, Arc::new(read)), desk);
        }
    }

    fn after(files: &mut Files, message: Message) -> String {
        let mut desk = Desk::default();

        files.update(message, &mut desk);
        settle(files, &mut desk);
        files.title()
    }

    fn files() -> Files {
        let mut files = Files::new(PathBuf::from("/"));

        after(&mut files, Message::Step(super::Step::Again));
        files
    }

    #[test]
    fn a_folder_that_cannot_be_read_leaves_the_one_shown() {
        let mut files = files();

        assert_eq!(
            after(&mut files, Message::Go(PathBuf::from("/nonexistent"))),
            "/"
        );
        assert_eq!(
            after(&mut files, Message::Go(PathBuf::from("/usr"))),
            "/usr"
        );
        assert_eq!(after(&mut files, Message::Up), "/");
        assert_eq!(
            files.shown().listing.chosen_paths(),
            [PathBuf::from("/usr")]
        );
        assert_eq!(after(&mut files, Message::Step(super::Step::Back)), "/usr");
    }

    #[test]
    fn a_folder_read_too_late_is_not_shown() {
        let mut files = files();
        let mut desk = Desk::default();
        let tab = files.tabs.focused().id;

        files.update(Message::Go(PathBuf::from("/usr")), &mut desk);

        let late = files.shown().asked.clone().unwrap();

        files.update(Message::Go(PathBuf::from("/etc")), &mut desk);

        let read = Folder::read(late.path, &files.mimes).map_err(Trouble::from);

        files.update(Message::Read(tab, late.number, Arc::new(read)), &mut desk);

        assert_eq!(files.title(), "/");

        settle(&mut files, &mut desk);

        assert_eq!(files.title(), "/etc");
    }

    #[test]
    fn every_tab_shows_a_folder_of_its_own() {
        let mut files = files();
        let mut desk = Desk::default();
        let first = files.tabs.focused().id;

        assert_eq!(
            after(&mut files, Message::GoInATab(PathBuf::from("/usr"))),
            "/usr"
        );
        assert_eq!(files.tabs.focused().title(), "usr");

        files.tab_asked(TabAsked::Focus(first), &mut desk);

        assert_eq!(files.title(), "/");

        files.tab_asked(TabAsked::Close(first), &mut desk);

        assert_eq!(files.title(), "/usr");
        assert_eq!(files.seen.len(), 1);
    }

    #[test]
    fn a_folder_opens_where_it_is_and_a_typed_path_goes_there() {
        let mut files = files();

        after(&mut files, Message::Seek("usr".to_owned()));

        assert_eq!(files.shown().listing.order.len(), 1);
        assert_eq!(after(&mut files, Message::Picked(Pick::Open(0))), "/usr");

        after(&mut files, Message::TypeAPath);
        after(&mut files, Message::Typed("../etc/passwd".to_owned()));

        assert_eq!(after(&mut files, Message::GoToWhatIsTyped), "/etc");
        assert_eq!(files.shown().listing.chosen.count(), 1);
    }

    #[test]
    fn a_second_press_on_a_head_turns_the_order_around() {
        let mut files = files();
        let by = Arranging::By(vde_toolkit::config::Sorted::Size);

        after(&mut files, Message::Arrange(by));

        assert!(!files.by.is_falling);

        after(&mut files, Message::Arrange(by));

        assert!(files.by.is_falling);
    }

    #[test]
    fn only_files_settings_are_written_and_nothing_when_unchanged() {
        let folder = std::env::temp_dir().join(format!("vde-files-keep-{}", std::process::id()));
        let path = folder.join("settings.toml");
        let usual = vde_toolkit::config::Files::default();

        super::keep_files(&vde_toolkit::config::Lock::on(&path).unwrap(), &usual).unwrap();

        assert!(!path.exists());

        vde_toolkit::config::Settings::change_at(&path, |settings| {
            settings.desks.count = 7;
        })
        .unwrap();

        let changed = vde_toolkit::config::Files {
            shows_hidden: true,
            ..usual
        };

        super::keep_files(&vde_toolkit::config::Lock::on(&path).unwrap(), &changed).unwrap();

        let now = vde_toolkit::config::Settings::read(&path).unwrap();

        assert_eq!(now.desks.count, 7);
        assert!(now.files.shows_hidden);

        let _ = std::fs::remove_dir_all(&folder);
    }
}
