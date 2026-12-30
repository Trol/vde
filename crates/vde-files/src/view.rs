use std::{
    collections::{HashMap, HashSet},
    env,
    path::{Path, PathBuf},
    rc::Rc,
};

use jiff::ZonedDateTime;
use vde_core::{Picture, Pixels, Size as Extent};
use vde_dates::Dates;
use vde_programs::{Entry as Program, FOLDER};
use vde_shares::{Address, Joined, Neighbour};
use vde_status::{Drive, Make};
use vde_toolkit::{
    Button, Carried, Cell, Column, Crumb, Element, Frame, Head, Item, Leaf, Line, Many, Menus,
    Picks, SecretTyping, Setting, Spot, Text, Tone, Typing,
    config::{self, Arranged, Sorted},
    widgets::{Icon, Number, Size},
};
use vde_work::{
    Allowed, Clash, Entry, Error as WorkError, May, UNKNOWN, Weight, Whose, can_be_run,
    checked_name, is_a_bin, is_far_away, name_of, spelled, title_of,
};

use crate::{
    admin::Asking,
    choosing,
    counts::Counts,
    doing::{Deed, Running},
    files::{Arranging, Files, Message},
    menus::{self, Around, Menu, SORTED},
    pictures::{Pictures, Wanted},
    places::{Place, Places},
    plugged::{self, Plug},
    seen::{Listing, Step},
    shares::{Field, Net, Stage, is_let_go_here},
    words::{counted, sized, when},
};

pub const ARRANGING: &str = "arranging";
pub const OPENING: &str = "opening";
pub const ABOUT: &str = "about";
pub const NAMING: &str = "naming";
pub const CLASHING: &str = "clashing";
pub const UNLOCKING: &str = "unlocking";
pub const VISITING: &str = "visiting";
pub const TROUBLES: &str = "troubles";

const SIZE: f32 = 110.0;
const KIND: f32 = 180.0;
const CHANGED: f32 = 170.0;
const FINER: u32 = 2;
const IN_A_LINE: u32 = 26;

struct Shown {
    listing: Listing,
    pictures: Rc<Pictures>,
    places: Rc<Places>,
    by: config::Files,
    menu: Menus<Message>,
    now: ZonedDateTime,
    dates: Dates,
    cut: Rc<HashSet<PathBuf>>,
    counts: Option<Rc<Counts>>,
}

pub fn of(files: &Files) -> Element<Message> {
    const BESIDE: f32 = 10.0;
    const ABOVE: f32 = 8.0;

    let is_admin = files.admin.helper().is_some();
    let mut head = vec![toolbar(files)];
    let mut foot: Vec<Element<Message>> = files.doing.running.iter().filter_map(going).collect();

    if is_admin {
        head.push(Element::row(vec![
            Element::toned(
                "You are the administrator: what you change here may break this computer",
                Tone::Warning,
            ),
            Element::Spread,
            Element::button("Stop", Message::Admin(Asking::Stop)),
        ]));
    }

    match &files.chooser {
        Some(chooser) => foot.extend(choosing::foot(files, chooser)),
        None => foot.push(told_below(files)),
    }

    let into = files.shown().path().to_path_buf();
    let is_a_list = files.by.arranged == Arranged::List && !files.shown().listing.order.is_empty();

    let body = if is_a_list {
        Element::column(vec![
            Element::around(BESIDE, ABOVE / 2.0, heads(&files.by)),
            contents(files, into, (BESIDE, 0.0)),
        ])
    } else {
        contents(files, into, (BESIDE, ABOVE))
    };

    Element::framed(Frame {
        aside: Some(Element::scrolled("places", places(files))),
        head: Some(Element::column(head)),
        body,
        foot: Some(Element::column(foot)),
    })
}

fn toolbar(files: &Files) -> Element<Message> {
    let seen = files.shown();
    let step = |icon, step, told: &str| {
        Element::icon(icon, seen.can_go(step).then_some(Message::Step(step))).told(told)
    };
    let above = seen.path().parent().map(|_| Message::Up);
    let path = if let Some(typed) = &files.typed {
        Element::Typing(Typing {
            key: "path".to_owned(),
            text: typed.clone(),
            unless_typed: "Type a path".to_owned(),
            icon: Some(Icon::Folder),
            takes_the_keys: true,
            is_wide: true,
            selects: Some(typed.len()),
            typed: Rc::new(Message::Typed),
            entered: Some(Message::GoToWhatIsTyped),
        })
    } else if let Some(sought) = &seen.sought {
        Element::Typing(Typing {
            key: "sought".to_owned(),
            text: sought.clone(),
            unless_typed: format!("Find in {}", title_of(seen.path())),
            icon: Some(Icon::Search),
            takes_the_keys: true,
            is_wide: true,
            selects: None,
            typed: Rc::new(Message::Seek),
            entered: (!seen.listing.order.is_empty())
                .then_some(Message::Picked(vde_toolkit::Pick::Open(0))),
        })
    } else {
        Element::Crumbs(crumbs(seen.path(), files), Some(Message::TypeAPath))
    };
    let seeking = match seen.sought {
        Some(_) => (Icon::Close, Message::StopTyping, "Stop finding"),
        None => (
            Icon::Search,
            Message::Seek(String::new()),
            "Find in this folder",
        ),
    };
    let arranged = |icon, arranged| (icon, Message::Arrange(Arranging::As(arranged)));
    let shown_as = Element::setting(
        "",
        "",
        Setting::Icons {
            options: vec![
                arranged(Icon::Grid, Arranged::Grid),
                arranged(Icon::List, Arranged::List),
            ],
            chosen: Some(match files.by.arranged {
                Arranged::Grid => 0,
                Arranged::List => 1,
            }),
        },
        None,
    );

    Element::row(vec![
        step(Icon::Back, Step::Back, "Back"),
        step(Icon::Arrow, Step::Forward, "Forward"),
        Element::icon(Icon::Above, above).told("The folder above"),
        path,
        Element::icon(seeking.0, Some(seeking.1)).told(seeking.2),
        shown_as,
        Element::icon(Icon::Sliders, None)
            .told("How files are shown")
            .raises(ARRANGING),
    ])
}

fn crumbs(path: &Path, files: &Files) -> Vec<Crumb<Message>> {
    let bin = path.ancestors().find(|folder| is_a_bin(folder));
    let drives = files
        .plugged
        .drives
        .iter()
        .filter_map(|drive| Some((drive.at.as_deref()?, plugged::name_of(drive))));
    let shares = files
        .shares
        .joined
        .iter()
        .map(|share| (share.at.as_path(), name_of_a_share(files, share)));

    let drive = drives.chain(shares).find(|(at, _)| path.starts_with(at));
    let of_the_drive = drive.as_ref().map(|(at, _)| *at);
    let home = env::home_dir().filter(|home| path.starts_with(home));

    let mut folders: Vec<&Path> = path
        .ancestors()
        .take_while(|folder| {
            bin.or(of_the_drive)
                .or(home.as_deref())
                .is_none_or(|first| folder.starts_with(first))
        })
        .collect();

    folders.reverse();
    folders
        .into_iter()
        .map(|folder| {
            let path = folder.to_path_buf();

            Crumb {
                text: drive
                    .as_ref()
                    .filter(|(at, _)| *at == folder)
                    .map_or_else(|| title_of(folder), |(_, name)| name.clone()),
                means: Message::Go(path.clone()),
                menu: Some(Rc::new(move || menus::of_a_place(path.clone(), false))),
            }
        })
        .collect()
}

fn places(files: &Files) -> Element<Message> {
    let of_a_place = |place: &Place, is_a_favourite: bool| {
        let (path, into) = (place.path.clone(), place.path.clone());

        Element::Spot(Spot {
            is_chosen: files.shown().path() == place.path,
            menu: Some(Rc::new(move || {
                menus::of_a_place(path.clone(), is_a_favourite)
            })),
            ..Spot::of(place.sign, &place.name, Message::Go(place.path.clone()))
        })
        .takes(move |paths| Message::Do(Deed::Drop(paths, into.clone())))
    };
    let Places { own, favourites } = &*files.places;

    let groups = [
        (
            "Places",
            own.iter().map(|place| of_a_place(place, false)).collect(),
        ),
        (
            "Favourites",
            favourites
                .iter()
                .map(|place| of_a_place(place, true))
                .collect(),
        ),
        (
            "Drives",
            [this_computer(files)]
                .into_iter()
                .chain(
                    files
                        .plugged
                        .drives
                        .iter()
                        .map(|drive| drive_of(files, drive)),
                )
                .collect(),
        ),
        (
            "Network",
            files
                .shares
                .joined
                .iter()
                .map(|share| share_of(files, share))
                .chain(files.shares.around.iter().map(neighbour_of))
                .chain([Element::Spot(Spot::of(
                    Icon::Plus,
                    "Connect to a share",
                    Message::Net(Net::Connect),
                ))])
                .collect::<Vec<_>>(),
        ),
    ];

    Element::column(
        groups
            .into_iter()
            .filter(|(_, spots)| !spots.is_empty())
            .flat_map(|(name, spots)| [heading(name)].into_iter().chain(spots))
            .collect(),
    )
}

fn heading(name: &str) -> Element<Message> {
    const BESIDE: f32 = 11.0;
    const ABOVE: f32 = 2.0;

    Element::around(BESIDE, ABOVE, Element::label(name))
}

fn is_a_part_of_the_computer(files: &Files) -> bool {
    let path = files.shown().path();
    let is_below = |at: &Path| path.starts_with(at);
    let is_a_place = files
        .places
        .own
        .iter()
        .chain(&files.places.favourites)
        .any(|place| is_below(&place.path));
    let is_a_drive = files
        .plugged
        .drives
        .iter()
        .filter_map(|drive| drive.at.as_deref())
        .any(is_below);
    let is_a_share = files.shares.joined.iter().any(|share| is_below(&share.at));

    !is_a_place && !is_a_drive && !is_a_share
}

fn this_computer(files: &Files) -> Element<Message> {
    let root = PathBuf::from(plugged::THIS_COMPUTER);
    let (full, into) = (files.plugged.full.get(&root).copied(), root.clone());
    let of_the_menu = root.clone();

    Element::Spot(Spot {
        full,
        is_chosen: is_a_part_of_the_computer(files),
        menu: Some(Rc::new(move || {
            menus::of_a_place(of_the_menu.clone(), false)
        })),
        ..Spot::of(Icon::Drive, "This computer", Message::Go(root))
    })
    .takes(move |paths| Message::Do(Deed::Drop(paths, into.clone())))
}

fn drive_of(files: &Files, drive: &Drive) -> Element<Message> {
    let of_the_menu = drive.clone();
    let can_be_let_go = drive.at.is_some() && drive.make != Make::BuiltIn;
    let at = drive.at.as_ref();

    let spot = Element::Spot(Spot {
        tone: if at.is_some() {
            Tone::Plain
        } else {
            Tone::Faint
        },
        full: at.and_then(|at| files.plugged.full.get(at)).copied(),
        is_chosen: at.is_some_and(|at| files.shown().path().starts_with(at)),
        end: can_be_let_go.then(|| (Icon::Eject, Message::Plug(Plug::LetGo(drive.clone())))),
        menu: Some(Rc::new(move || menus::of_a_drive(&of_the_menu))),
        ..Spot::of(
            plugged::sign_of(drive),
            plugged::name_of(drive),
            Message::Plug(Plug::Open(drive.clone())),
        )
    });

    match drive.at.clone() {
        Some(into) => spot.takes(move |paths| Message::Do(Deed::Drop(paths, into.clone()))),
        None => spot,
    }
}

fn name_of_a_share(files: &Files, share: &Joined) -> String {
    format!("{} on {}", share.share, files.shares.called(&share.host))
}

fn share_of(files: &Files, share: &Joined) -> Element<Message> {
    let (into, of_the_menu) = (share.at.clone(), share.clone());

    Element::Spot(Spot {
        is_chosen: files.shown().path().starts_with(&share.at),
        end: is_let_go_here(share)
            .then(|| (Icon::Eject, Message::Net(Net::LetGo(share.at.clone())))),
        menu: Some(Rc::new(move || menus::of_a_share(&of_the_menu))),
        ..Spot::of(Icon::Network, &share.share, Message::Go(share.at.clone()))
    })
    .takes(move |paths| Message::Do(Deed::Drop(paths, into.clone())))
    .told(name_of_a_share(files, share))
}

fn neighbour_of(neighbour: &Neighbour) -> Element<Message> {
    Element::Spot(Spot::of(
        Icon::Screen,
        &neighbour.name,
        Message::Net(Net::Visit(Address::of_a_host(&neighbour.address))),
    ))
}

pub fn visiting(files: &Files) -> Option<Leaf<Message>> {
    let visit = files.shares.visit.as_ref()?;
    let host = visit
        .address
        .as_ref()
        .map_or("", |address| files.shares.called(&address.host));
    let goes_on = visit.can_go_on().then_some(Message::Net(Net::GoOn));
    let field = |field, text: &str, unless_typed: &str, takes_the_keys| {
        Element::Typing(Typing {
            key: format!("visiting {field:?}"),
            text: text.to_owned(),
            unless_typed: unless_typed.to_owned(),
            icon: Some(match field {
                Field::Address => Icon::Network,
                Field::Name => Icon::Pencil,
            }),
            takes_the_keys,
            is_wide: true,
            selects: None,
            typed: Rc::new(move |text| Message::Net(Net::Typed(field, text))),
            entered: goes_on.clone(),
        })
    };

    let mut parts = match &visit.stage {
        Stage::Address => vec![
            Element::heading("Connect to a share"),
            field(Field::Address, &visit.typed, "smb://computer/share", true),
        ],

        Stage::Asking | Stage::Joining => vec![
            Element::heading(host),
            small("Waiting for an answer…".to_owned()),
        ],

        Stage::Login => vec![
            Element::heading(format!("{host} asks who you are")),
            field(Field::Name, &visit.login.name, "Name", false),
            Element::Secret(SecretTyping {
                key: "visiting Password".to_owned(),
                text: visit.login.password.clone(),
                unless_typed: "Password".to_owned(),
                icon: Some(Icon::Lock),
                takes_the_keys: true,
                is_wide: true,
                is_hidden: true,
                typed: Rc::new(|password| Message::Net(Net::Password(password))),
                entered: goes_on.clone(),
            }),
        ],

        Stage::Shares(shares) if shares.is_empty() => vec![
            Element::heading(host),
            small("It shares nothing with you.".to_owned()),
        ],

        Stage::Shares(shares) => std::iter::once(Element::heading(host))
            .chain(shares.iter().map(|share| {
                Element::Item(Item {
                    icon: Some(Icon::Folder),
                    picture: icon(&files.pictures, "folder-remote", 20),
                    text: share.name.clone(),
                    tone: Tone::Plain,
                    about: share.about.clone(),
                    is_chosen: false,
                    means: Some(Message::Net(Net::Open(share.name.clone()))),
                    menu: None,
                })
            }))
            .collect(),
    };

    if let Some(trouble) = &visit.trouble {
        parts.push(Element::toned(trouble.clone(), Tone::Danger));
    }

    let mut answers = vec![
        Element::Spread,
        Element::button("Not now", Message::Do(Deed::NotNow)),
    ];

    if matches!(visit.stage, Stage::Address | Stage::Login) {
        answers.push(Element::Button(Button {
            text: "Connect".to_owned(),
            icon: None,
            is_main: true,
            means: goes_on.clone(),
        }));
    }

    parts.push(Element::row(answers));

    Some(Leaf {
        view: Element::column(parts),
        wide: 420.0,
        tallest: 440.0,
    })
}

pub fn unlocking(files: &Files) -> Option<Leaf<Message>> {
    let drive = files.plugged.locked.as_ref()?;
    let secret = &files.plugged.secret;
    let done = (!secret.is_empty()).then_some(Message::Plug(Plug::Unlock));

    Some(Leaf {
        view: Element::column(vec![
            Element::heading(format!("The password of {}", plugged::name_of(drive))),
            Element::Secret(SecretTyping {
                key: "unlocking".to_owned(),
                text: secret.clone(),
                unless_typed: "Password".to_owned(),
                icon: Some(Icon::Lock),
                takes_the_keys: true,
                is_wide: true,
                is_hidden: true,
                typed: Rc::new(|secret| Message::Plug(Plug::Typed(secret))),
                entered: done.clone(),
            }),
            Element::row(vec![
                Element::Spread,
                Element::button("Not now", Message::Do(Deed::NotNow)),
                Element::Button(Button {
                    text: "Open it".to_owned(),
                    icon: None,
                    is_main: true,
                    means: done,
                }),
            ]),
        ]),
        wide: 400.0,
        tallest: 240.0,
    })
}

fn heads(by: &config::Files) -> Element<Message> {
    let wide_of = |sorted| match sorted {
        Sorted::Name => None,
        Sorted::Size => Some(SIZE),
        Sorted::Kind => Some(KIND),
        Sorted::Changed => Some(CHANGED),
    };

    Element::Heads(
        SORTED
            .into_iter()
            .map(|(text, sorted)| Head {
                text: text.to_owned(),
                wide: wide_of(sorted),
                is_falling: (by.sorted == sorted).then_some(by.is_falling),
                means: Message::Arrange(Arranging::By(sorted)),
            })
            .collect(),
    )
}

fn contents(files: &Files, into: PathBuf, (beside, above): (f32, f32)) -> Element<Message> {
    const LINE: f32 = 42.0;
    const AROUND: f32 = 22.0;
    const TWO_LINES: f32 = 36.0;

    let seen = files.shown();
    let key = format!("{:?} {}", files.tabs.focused().id, seen.path().display());

    if seen.listing.order.is_empty() {
        let told = match (&seen.asked, &seen.sought) {
            (Some(_), _) => "",
            (None, Some(_)) => "Nothing here is called that",
            (None, None) if seen.listing.folder.entries.is_empty() => "This folder is empty",
            (None, None) => "This folder holds only hidden files",
        };

        return Element::scrolled(
            key,
            Element::Many(Many {
                is_ruled: false,
                count: 1,
                wide: None,
                tall: 120.0,
                made: Rc::new(move |_| Element::middle(Element::toned(told, Tone::Faint))),
                picks: None,
            })
            .takes(move |paths| Message::Do(Deed::Drop(paths, into.clone()))),
        );
    }

    let side = files.by.icon();
    let menu = menu_from(files, menus::of_what_is_chosen);
    let shown = Shown {
        listing: seen.listing.clone(),
        pictures: Rc::clone(&files.pictures),
        places: Rc::clone(&files.places),
        by: files.by.clone(),
        menu,
        now: ZonedDateTime::now(),
        dates: files.dates,
        cut: Rc::clone(&files.doing.cut),
        counts: (!is_far_away(seen.path())).then(|| Rc::clone(&files.counts)),
    };
    let (wide, tall) = match files.by.arranged {
        Arranged::Grid => (
            Some((side as f32 * 1.5).max(100.0)),
            side as f32 + AROUND + TWO_LINES * files.text.max(1.0),
        ),
        Arranged::List => (None, LINE * files.text.max(1.0)),
    };

    let many = Element::Many(Many {
        is_ruled: files.by.arranged == Arranged::List,
        count: seen.listing.order.len(),
        wide,
        tall,
        made: Rc::new(move |place| shown.element(place)),
        picks: Some(Picks {
            chosen: Rc::clone(&seen.listing.chosen),
            said: Rc::new(Message::Picked),
            menu: Some(menu_from(files, menus::of_the_folder)),
            gives: Some(what_is_carried(files, &seen.listing)),
        }),
    })
    .takes(move |paths| Message::Do(Deed::Drop(paths, into.clone())));

    Element::scrolled(key, Element::around(beside, above, many))
}

fn menu_from(files: &Files, menu: fn(&Around) -> Menu) -> Menus<Message> {
    let around = Around::of(files);

    Rc::new(move || menu(&around))
}

impl Shown {
    fn element(&self, place: usize) -> Element<Message> {
        let Some(entry) = self.listing.entry(place) else {
            return Element::Spread;
        };
        let is_chosen = self.listing.chosen.holds(place);
        let tone = if entry.is_broken {
            Tone::Danger
        } else if entry.is_hidden || self.is_cut(entry) {
            Tone::Faint
        } else {
            Tone::Plain
        };
        let bare = if entry.is_folder {
            Icon::Folder
        } else {
            Icon::File
        };

        let shown = match self.by.arranged {
            Arranged::Grid => Element::Cell(Cell {
                name: entry.shown.clone(),
                icon: bare,
                picture: self.picture_of(entry, self.by.icon()),
                side: self.by.icon() as f32,
                tone,
                is_chosen,
                means: None,
                menu: Some(Rc::clone(&self.menu)),
            }),

            Arranged::List => Element::Line(Line {
                icon: bare,
                picture: self.picture_of(entry, IN_A_LINE),
                text: entry.shown.clone(),
                tone,
                columns: self.columns_of(entry),
                is_chosen,
                means: None,
                menu: Some(Rc::clone(&self.menu)),
            }),
        };

        if entry.is_folder {
            let into = self.listing.folder.path.join(&entry.name);

            shown.takes(move |paths| Message::Do(Deed::Drop(paths, into.clone())))
        } else {
            shown
        }
    }

    fn is_cut(&self, entry: &Entry) -> bool {
        !self.cut.is_empty()
            && self
                .cut
                .contains(&self.listing.folder.path.join(&entry.name))
    }

    fn columns_of(&self, entry: &Entry) -> Vec<Column> {
        let kind = self
            .listing
            .folder
            .kinds
            .get(&entry.kind)
            .cloned()
            .unwrap_or_default();
        let size = if entry.is_broken {
            String::new()
        } else if entry.is_folder {
            self.count_of(entry)
        } else {
            sized(entry.size)
        };

        let told = [
            (
                match (entry.is_broken, entry.is_link) {
                    (true, _) => "Broken link".to_owned(),
                    (false, true) => format!("Link to {}", kind.to_lowercase()),
                    (false, false) => kind,
                },
                KIND,
            ),
            (size, SIZE),
            (when(entry.changed, &self.now, &self.dates), CHANGED),
        ];

        told.into_iter()
            .map(|(text, wide)| Column { text, wide })
            .collect()
    }

    fn count_of(&self, entry: &Entry) -> String {
        self.counts
            .as_ref()
            .filter(|_| !entry.is_link)
            .and_then(|counts| counts.of(self.listing.folder.path.join(&entry.name), entry.changed))
            .map(|count| count.told(self.by.shows_hidden))
            .unwrap_or_default()
    }

    fn picture_of(&self, entry: &Entry, side: u32) -> Option<Picture> {
        const SMALLEST: u32 = 128;

        let has_a_preview = self.by.shows_previews && entry.kind.starts_with("image/");
        let preview = has_a_preview
            .then(|| {
                self.pictures.of(Wanted::Preview {
                    path: self.listing.folder.path.join(&entry.name),
                    changed: entry.changed,
                    side: (side * FINER).max(SMALLEST),
                })
            })
            .flatten();

        let of_its_own = entry
            .is_folder
            .then(|| {
                self.places
                    .icon_of(&self.listing.folder.path.join(&entry.name))
            })
            .flatten();

        preview.or_else(|| icon(&self.pictures, of_its_own.unwrap_or(&entry.kind), side))
    }
}

fn icon(pictures: &Pictures, name: &str, side: u32) -> Option<Picture> {
    pictures.of(Wanted::Icon {
        name: name.to_owned(),
        side: side * FINER,
    })
}

fn told_below(files: &Files) -> Element<Message> {
    let seen = files.shown();
    let whole = seen.listing.order.len();
    let chosen: Vec<&Entry> = seen.listing.chosen_entries().collect();

    let told = if chosen.is_empty() {
        if seen.asked.is_some() && seen.listing.folder.entries.is_empty() {
            "Reading…".to_owned()
        } else {
            counted(whole)
        }
    } else {
        let files_alone = || chosen.iter().filter(|entry| !entry.is_folder);
        let size = files_alone().map(|entry| entry.size).sum();
        let of_all = format!("{} of {whole} chosen", chosen.len());

        if files_alone().next().is_none() {
            of_all
        } else {
            format!("{of_all} · {}", sized(size))
        }
    };
    let free = seen
        .listing
        .folder
        .space
        .filter(|space| space.whole > 0)
        .map(|space| format!("{} free", sized(space.free)))
        .unwrap_or_default();

    let mut parts = vec![small(told), Element::Spread, small(free)];

    if files.is_in_the_bin() && !seen.listing.order.is_empty() {
        parts.push(Element::button(
            "Empty the bin",
            Message::Do(Deed::EmptyTheBin),
        ));
    }

    Element::row(parts)
}

fn going(running: &Running) -> Option<Element<Message>> {
    const WIDE: f32 = 220.0;

    let told = running.told.as_ref()?;
    let share = told.done as f32 / told.whole.max(1) as f32;

    Some(Element::row(vec![
        small(format!("{} {}", running.name, told.name)),
        Element::Spread,
        small(format!("{:.0} %", share * 100.0)),
        Element::at_most(WIDE, Element::Progress(share)),
        Element::icon(Icon::Close, Some(Message::Do(Deed::Stop(running.number)))).told("Stop"),
    ]))
}

fn what_is_carried(files: &Files, listing: &Listing) -> Rc<dyn Fn() -> Carried> {
    const SIDE: u32 = 48;

    let (pictures, listing) = (Rc::clone(&files.pictures), listing.clone());
    let side = match files.by.arranged {
        Arranged::Grid => files.by.icon(),
        Arranged::List => IN_A_LINE,
    };

    Rc::new(move || Carried {
        paths: listing.chosen_paths(),
        seen: listing
            .chosen_entries()
            .next()
            .and_then(|entry| icon(&pictures, &entry.kind, side))
            .map(|picture| in_a_square(&picture, (SIDE * FINER) as i32).into()),
    })
}

pub fn naming(files: &Files) -> Option<Leaf<Message>> {
    let naming = files.doing.naming.as_ref()?;
    let checked = checked_name(&naming.name_for(&files.doing.typed));
    let done = checked.is_ok().then_some(Message::Do(Deed::TakeTheName));

    let mut parts = vec![
        Element::heading(naming.asked()),
        Element::Typing(Typing {
            key: "naming".to_owned(),
            text: files.doing.typed.clone(),
            unless_typed: "A name".to_owned(),
            icon: None,
            takes_the_keys: true,
            is_wide: true,
            selects: Some(naming.selects()),
            typed: Rc::new(|name| Message::Do(Deed::Named(name))),
            entered: done.clone(),
        }),
    ];

    if matches!(checked, Err(WorkError::TooLong { .. })) {
        parts.push(Element::toned("That name is too long", Tone::Danger));
    }

    parts.push(Element::row(vec![
        Element::Spread,
        Element::button("Not now", Message::Do(Deed::NotNow)),
        Element::Button(Button {
            text: "Done".to_owned(),
            icon: None,
            is_main: true,
            means: done,
        }),
    ]));

    Some(Leaf {
        view: Element::column(parts),
        wide: 400.0,
        tallest: 240.0,
    })
}

pub fn clashing(files: &Files) -> Option<Leaf<Message>> {
    const SHOWN: usize = 6;

    let there = files.doing.clashing.as_ref()?.clashes();
    let asked = match there.as_slice() {
        [path] => format!("{} is there already", name_of(path)),
        several => format!("{} of these are there already", several.len()),
    };
    let decide = |clash| Message::Do(Deed::Decide(clash));
    let mut parts = vec![Element::heading(asked)];

    if there.len() > 1 {
        let left = there.len().saturating_sub(SHOWN);

        parts.extend(
            there
                .iter()
                .take(SHOWN)
                .map(|path| Element::text(name_of(path))),
        );

        if left > 0 {
            parts.push(Element::toned(format!("and {left} more"), Tone::Faint));
        }
    }

    parts.push(Element::prose(
        "Folders are joined unless both are kept. What is replaced goes to the bin.",
        Tone::Faint,
    ));
    parts.push(Element::row(vec![
        Element::button("Not now", Message::Do(Deed::NotNow)),
        Element::Spread,
        Element::button(
            if there.len() == 1 {
                "Leave it"
            } else {
                "Leave those"
            },
            decide(Clash::Skip),
        ),
        Element::button("Replace", decide(Clash::Replace)),
        Element::main_button("Keep both", decide(Clash::KeepBoth)),
    ]));

    Some(Leaf {
        view: Element::column(parts),
        wide: 480.0,
        tallest: 420.0,
    })
}

pub fn troubles(files: &Files) -> Leaf<Message> {
    let troubles = &files.doing.troubles;
    let lines = troubles
        .iter()
        .map(|trouble| Element::prose(trouble.clone(), Tone::Plain))
        .collect();

    Leaf {
        view: Element::column(vec![
            Element::heading(format!("{} things could not be done", troubles.len())),
            Element::scrolled("troubles", Element::column(lines)),
            Element::row(vec![
                Element::Spread,
                Element::main_button("Well", Message::Do(Deed::NotNow)),
            ]),
        ]),
        wide: 520.0,
        tallest: 420.0,
    }
}

pub fn arranging(files: &Files) -> Leaf<Message> {
    let by = &files.by;
    let arrange = |arranging| Message::Arrange(arranging);
    let choice = |name: &str, options, chosen| Element::Setting {
        name: name.to_owned(),
        about: String::new(),
        control: Setting::Choice { options, chosen },
        undo: None,
    };
    let sorted = SORTED
        .into_iter()
        .map(|(name, sorted)| (name.to_owned(), arrange(Arranging::By(sorted))))
        .collect();

    Leaf {
        view: Element::column(vec![
            choice(
                "Shown as",
                vec![
                    ("Icons".to_owned(), arrange(Arranging::As(Arranged::Grid))),
                    ("A list".to_owned(), arrange(Arranging::As(Arranged::List))),
                ],
                Some(usize::from(by.arranged == Arranged::List)),
            ),
            choice(
                "Sorted by",
                sorted,
                SORTED.iter().position(|(_, sorted)| *sorted == by.sorted),
            ),
            Element::switch(
                "The other way around",
                by.is_falling,
                arrange(Arranging::Falling(!by.is_falling)),
            ),
            Element::switch(
                "Folders first",
                by.puts_folders_first,
                arrange(Arranging::FoldersFirst(!by.puts_folders_first)),
            ),
            Element::switch(
                "Hidden files",
                by.shows_hidden,
                arrange(Arranging::Hidden(!by.shows_hidden)),
            ),
            Element::switch(
                "Previews of pictures",
                by.shows_previews,
                arrange(Arranging::Previews(!by.shows_previews)),
            ),
            Element::Setting {
                name: "Size of the icons".to_owned(),
                about: String::new(),
                control: Setting::Slider {
                    number: Number {
                        value: f64::from(by.icon()),
                        least: f64::from(config::Files::SMALLEST),
                        most: f64::from(config::Files::LARGEST),
                        step: 8.0,
                        unit: "",
                        is_whole: true,
                        is_slid: true,
                        is_said_at_the_end: false,
                    },
                    slid: Rc::new(|size| Message::Arrange(Arranging::IconSize(size as u32))),
                },
                undo: None,
            },
        ]),
        wide: 440.0,
        tallest: 420.0,
    }
}

pub fn opening(files: &Files) -> Leaf<Message> {
    let opening = &files.opening;
    let item = |program: &Program| {
        Element::Item(Item {
            icon: Some(Icon::Window),
            picture: program
                .icon
                .as_deref()
                .and_then(|name| icon(&files.pictures, name, 20)),
            text: program.name.clone(),
            tone: Tone::Plain,
            about: String::new(),
            is_chosen: false,
            means: Some(Message::OpenWith(program.id.clone(), opening.files.clone())),
            menu: None,
        })
    };
    let able = files.openers.of(&opening.kind, &files.mimes);
    let is_able: HashMap<&str, ()> = able
        .iter()
        .map(|program| (program.id.as_str(), ()))
        .collect();
    let others = files
        .openers
        .programs()
        .iter()
        .filter(|program| !is_able.contains_key(program.id.as_str()));
    let kind = files.mimes.name_of(&opening.kind);
    let asked = match opening.files.as_slice() {
        [file] => format!("Open {} with", name_of(file)),
        several => format!("Open {} files with", several.len()),
    };
    let mut programs = Vec::new();

    if !able.is_empty() {
        programs.push(heading("Made for it"));
        programs.extend(able.iter().map(|program| item(program)));
        programs.push(heading("All programs"));
    }

    programs.extend(others.map(item));

    Leaf {
        view: Element::column(vec![
            Element::heading(asked),
            Element::scrolled("programs", Element::column(programs)),
            Element::Parting,
            Element::switch(
                if opening.kind == FOLDER {
                    "Always open folders with it".to_owned()
                } else {
                    format!("Always, for every {}", kind.to_lowercase())
                },
                opening.is_usual,
                Message::MakeItUsual(!opening.is_usual),
            ),
        ]),
        wide: 400.0,
        tallest: 480.0,
    }
}

pub fn about(files: &Files) -> Leaf<Message> {
    const SIDE: u32 = 48;

    let about = &files.doing.about;
    let first = about.all.first();
    let title = match about.all.as_slice() {
        [one] => title_of(&one.path),
        several => format!("{} things", several.len()),
    };
    let kind = about.shared(|one| files.kind_of(&one.path));
    let picture = icon(
        &files.pictures,
        kind.as_deref().unwrap_or(UNKNOWN),
        files.by.icon(),
    );
    let named = kind.as_deref().map(|kind| files.mimes.name_of(kind));

    let mut head = vec![Element::column(vec![
        Element::title(title),
        small(
            named
                .clone()
                .unwrap_or_else(|| "Of several kinds".to_owned()),
        ),
    ])];

    if let Some(picture) = picture {
        head.insert(0, Element::Picture(picture, SIDE as f32));
    }

    let mut parts = vec![Element::row(head), Element::Parting];

    parts.extend(facts(files).into_iter().map(|(name, said)| {
        Element::Item(Item {
            icon: None,
            picture: None,
            text: name.to_owned(),
            tone: Tone::Faint,
            about: said,
            is_chosen: false,
            means: None,
            menu: None,
        })
    }));

    if let (Some(kind), Some(one)) = (&kind, first)
        && !one.is_folder
    {
        parts.push(opened_with(files, kind));
    }

    parts.push(heading("Who may do what"));
    parts.extend(allowed(files));

    Leaf {
        view: Element::column(parts),
        wide: 520.0,
        tallest: 640.0,
    }
}

fn facts(files: &Files) -> Vec<(&'static str, String)> {
    let about = &files.doing.about;
    let now = ZonedDateTime::now();
    let mut facts = Vec::new();

    if let Some(folder) = about
        .shared(|one| one.path.parent().map(Path::to_path_buf))
        .flatten()
    {
        facts.push(("In", folder.display().to_string()));
    }

    let Weight {
        files: count,
        folders,
        bytes,
        on_the_drive,
    } = about.weight;
    let still = if about.is_counted { "" } else { "…" };

    facts.push((
        "Size",
        format!(
            "{}, {} on the drive{still}",
            sized(bytes),
            sized(on_the_drive)
        ),
    ));

    if about.all.iter().any(|one| one.is_folder) {
        let themselves = about.all.iter().filter(|one| one.is_folder).count() as u64;
        let inside = folders.saturating_sub(themselves);

        facts.push(("Holds", format!("{count} files, {inside} folders{still}")));
    }

    if let [one] = about.all.as_slice() {
        facts.extend(
            one.points_to
                .as_ref()
                .map(|aim| ("Points to", aim.display().to_string())),
        );
        facts.push(("Changed", when(one.changed, &now, &files.dates)));
        facts.push(("Read", when(one.read, &now, &files.dates)));
        facts.extend(
            one.made
                .map(|made| ("Made", when(made, &now, &files.dates))),
        );
    }

    facts
}

fn opened_with(files: &Files, kind: &str) -> Element<Message> {
    let programs = files.openers.of(kind, &files.mimes);
    let usual = programs.first().map(|program| program.name.clone());

    Element::Item(Item {
        icon: None,
        picture: None,
        text: "Opens with".to_owned(),
        tone: Tone::Faint,
        about: usual.unwrap_or_else(|| "Nothing yet".to_owned()),
        is_chosen: false,
        means: Some(Message::ChooseAProgram(files.doing.about.paths())),
        menu: None,
    })
}

fn allowed(files: &Files) -> Vec<Element<Message>> {
    let about = &files.doing.about;
    let are_folders = about.shared(|one| one.is_folder);
    let mode = about.shared(|one| one.mode);
    let owner = about.shared(|one| one.owner).map_or_else(
        || "Several people".to_owned(),
        |owner| about.people.of(owner),
    );
    let group = about.shared(|one| one.group);
    let spelled = mode.map(spelled).unwrap_or_default();
    let mut parts = Vec::new();

    let is_the_machine = files.admin.helper().is_some();

    if !about.are_theirs() && !is_the_machine {
        let group = group
            .map(|group| about.groups.of(group))
            .unwrap_or_default();

        for (name, said) in [("Owner", owner), ("Group", group), ("Allowed", spelled)] {
            parts.push(Element::Item(Item {
                icon: None,
                picture: None,
                text: name.to_owned(),
                tone: Tone::Faint,
                about: said,
                is_chosen: false,
                means: None,
                menu: None,
            }));
        }

        return parts;
    }

    for (name, whose) in Whose::ALL {
        let options = May::ALL
            .into_iter()
            .map(|may| {
                (
                    may.name(are_folders == Some(true)).to_owned(),
                    Message::Do(Deed::Allow(Allowed::To(whose, may))),
                )
            })
            .collect();
        let chosen = mode
            .and_then(|mode| May::of(mode, whose))
            .and_then(|may| May::ALL.iter().position(|known| *known == may));

        parts.push(Element::Setting {
            name: name.to_owned(),
            about: match whose {
                Whose::Owner => owner.clone(),
                Whose::Group => group
                    .map(|group| about.groups.of(group))
                    .unwrap_or_default(),
                Whose::Others => String::new(),
            },
            control: Setting::Choice { options, chosen },
            undo: None,
        });
    }

    if are_folders == Some(false) {
        let is_run = mode.is_some_and(can_be_run);

        parts.push(Element::switch(
            "May be run as a program",
            is_run,
            Message::Do(Deed::Allow(Allowed::ToBeRun(!is_run))),
        ));
    }

    if is_the_machine {
        let now = about.shared(|one| one.owner);
        let people = about.people_to_choose();

        parts.push(Element::Setting {
            name: "Owner".to_owned(),
            about: String::new(),
            control: Setting::Choice {
                chosen: people.iter().position(|(_, number)| now == Some(*number)),
                options: people
                    .into_iter()
                    .map(|(name, number)| (name, Message::Do(Deed::Allow(Allowed::Owner(number)))))
                    .collect(),
            },
            undo: None,
        });
    }

    parts.push(Element::Item(Item {
        icon: None,
        picture: None,
        text: "Group".to_owned(),
        tone: Tone::Plain,
        about: group.map_or_else(
            || "Several groups".to_owned(),
            |group| about.groups.of(group),
        ),
        is_chosen: files.doing.shows_the_groups,
        means: Some(Message::Do(Deed::ShowTheGroups)),
        menu: None,
    }));

    if files.doing.shows_the_groups {
        parts.extend(about.groups_to_choose().into_iter().map(|(name, other)| {
            Element::Item(Item {
                icon: Some(if group == Some(other) {
                    Icon::Check
                } else {
                    Icon::Minus
                }),
                picture: None,
                text: name,
                tone: Tone::Plain,
                about: String::new(),
                is_chosen: false,
                means: Some(Message::Do(Deed::Allow(Allowed::Group(other)))),
                menu: None,
            })
        }));
    }

    let mut foot = vec![small(spelled), Element::Spread];

    if are_folders == Some(true) {
        foot.push(Element::button(
            "The same for everything inside",
            Message::Do(Deed::AllowInside),
        ));
    }

    parts.push(Element::row(foot));
    parts
}

fn in_a_square(picture: &Pixels, side: i32) -> Pixels {
    let longest = picture.size.width.max(picture.size.height).max(1);
    let fitting = |length: i32| (length * side / longest).max(1);
    let small = vde_picture::scaled(
        picture,
        Extent {
            width: fitting(picture.size.width),
            height: fitting(picture.size.height),
        },
    );
    let mut square = Pixels::clear(Extent {
        width: side,
        height: side,
    });
    let row = small.size.width as usize * Pixels::BYTES_OF_ONE;
    let whole = side as usize * Pixels::BYTES_OF_ONE;
    let left = (side - small.size.width) as usize / 2 * Pixels::BYTES_OF_ONE;
    let above = (side - small.size.height) as usize / 2;

    for (line, bytes) in small.bytes.chunks(row).enumerate() {
        let start = (above + line) * whole + left;

        square.bytes[start..start + row].copy_from_slice(bytes);
    }

    square
}

fn small(text: String) -> Element<Message> {
    Element::Text(Text {
        text,
        size: Size::Small,
        tone: Tone::Faint,
        is_bold: false,
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use vde_core::{Pixels, Size};

    use super::{Files, crumbs, in_a_square};

    #[test]
    fn what_is_carried_stands_in_the_middle_of_a_square() {
        let wide = Pixels {
            size: Size {
                width: 8,
                height: 4,
            },
            bytes: vec![255; 8 * 4 * Pixels::BYTES_OF_ONE],
        };
        let square = in_a_square(&wide, 4);
        let row = |at: usize| square.bytes[at * 16..(at + 1) * 16].to_vec();

        assert_eq!(row(0), [0; 16]);
        assert_eq!(row(1), [255; 16]);
        assert_eq!(row(2), [255; 16]);
        assert_eq!(row(3), [0; 16]);
    }

    #[test]
    fn a_path_is_told_from_where_it_begins() {
        let told: Vec<String> = crumbs(
            Path::new("/usr/share"),
            &Files::new(PathBuf::from("/usr/share")),
        )
        .into_iter()
        .map(|crumb| crumb.text)
        .collect();

        assert_eq!(told, ["This computer", "usr", "share"]);
    }
}
