use std::{collections::HashMap, env, path::Path, rc::Rc};

use jiff::ZonedDateTime;
use vde_core::Picture;
use vde_programs::{Entry as Program, FOLDER};
use vde_toolkit::{
    Cell, Column, Crumb, Element, Head, Item, Leaf, Line, Many, Menus, Picks, Setting, Text, Tone,
    Typing,
    config::{self, Arranged, Sorted},
    widgets::{Icon, Number, Size},
};

use crate::{
    files::{Arranging, Files, Message},
    folder::{Entry, name_of},
    menus::{self, Around, Menu, SORTED},
    pictures::{Pictures, Wanted},
    places::Place,
    seen::{Listing, Step},
    words::{counted, sized, when},
};

pub const ARRANGING: &str = "arranging";
pub const OPENING: &str = "opening";

const SIZE: f32 = 86.0;
const KIND: f32 = 170.0;
const CHANGED: f32 = 140.0;
const FINER: u32 = 2;

struct Shown {
    listing: Listing,
    pictures: Rc<Pictures>,
    by: config::Files,
    menu: Menus<Message>,
    now: ZonedDateTime,
}

pub fn of(files: &Files) -> Element<Message> {
    const ASIDE: f32 = 176.0;

    let mut parts = vec![toolbar(files)];

    if files.by.arranged == Arranged::List && !files.shown().listing.order.is_empty() {
        parts.push(heads(&files.by));
    }

    parts.push(contents(files));
    parts.push(foot(files));

    Element::row(vec![
        Element::at_most(ASIDE, Element::scrolled("places", places(files))),
        Element::column(parts),
    ])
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
            is_secret: false,
            typed: Rc::new(Message::Typed),
            entered: Some(Message::GoToWhatIsTyped),
        })
    } else if let Some(sought) = &seen.sought {
        Element::Typing(Typing {
            key: "sought".to_owned(),
            text: sought.clone(),
            unless_typed: format!("Find in {}", seen.title()),
            icon: Some(Icon::Search),
            takes_the_keys: true,
            is_wide: true,
            is_secret: false,
            typed: Rc::new(Message::Seek),
            entered: (!seen.listing.order.is_empty())
                .then_some(Message::Picked(vde_toolkit::Pick::Open(0))),
        })
    } else {
        Element::Crumbs(crumbs(seen.path()), Some(Message::TypeAPath))
    };
    let seeking = match seen.sought {
        Some(_) => (Icon::Close, Message::StopTyping, "Stop finding"),
        None => (
            Icon::Search,
            Message::Seek(String::new()),
            "Find in this folder",
        ),
    };
    let arranged = match files.by.arranged {
        Arranged::Grid => (Icon::Rows, Arranged::List, "Show a list"),
        Arranged::List => (Icon::Grid, Arranged::Grid, "Show icons"),
    };

    Element::row(vec![
        step(Icon::Left, Step::Back, "Back"),
        step(Icon::Right, Step::Forward, "Forward"),
        Element::icon(Icon::Up, above).told("The folder above"),
        path,
        Element::icon(seeking.0, Some(seeking.1)).told(seeking.2),
        Element::icon(
            arranged.0,
            Some(Message::Arrange(Arranging::As(arranged.1))),
        )
        .told(arranged.2),
        Element::icon(Icon::Settings, None)
            .told("How files are shown")
            .raises(ARRANGING),
    ])
}

fn crumbs(path: &Path) -> Vec<Crumb<Message>> {
    let home = env::home_dir().filter(|home| path.starts_with(home));
    let mut folders: Vec<&Path> = path
        .ancestors()
        .take_while(|folder| home.as_deref().is_none_or(|home| folder.starts_with(home)))
        .collect();

    folders.reverse();
    folders
        .into_iter()
        .map(|folder| {
            let path = folder.to_path_buf();

            Crumb {
                text: if Some(folder) == home.as_deref() {
                    "Home".to_owned()
                } else if folder.parent().is_none() {
                    "This computer".to_owned()
                } else {
                    name_of(folder)
                },
                means: Message::Go(path.clone()),
                menu: Some(Rc::new(move || menus::of_a_place(path.clone(), false))),
            }
        })
        .collect()
}

fn places(files: &Files) -> Element<Message> {
    let item = |place: &Place, is_a_favourite: bool| {
        let path = place.path.clone();

        Element::Item(Item {
            icon: Some(Icon::Folder),
            picture: icon(&files.pictures, place.icon, 20),
            text: place.name.clone(),
            tone: Tone::Plain,
            about: String::new(),
            is_chosen: files.shown().path() == place.path,
            means: Some(Message::Go(path.clone())),
            menu: Some(Rc::new(move || {
                menus::of_a_place(path.clone(), is_a_favourite)
            })),
        })
    };
    let mut parts: Vec<Element<Message>> = files
        .places
        .own
        .iter()
        .map(|place| item(place, false))
        .collect();

    if !files.places.favourites.is_empty() {
        parts.push(heading("Favourites"));
        parts.extend(
            files
                .places
                .favourites
                .iter()
                .map(|place| item(place, true)),
        );
    }

    Element::column(parts)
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

fn contents(files: &Files) -> Element<Message> {
    const LINE: f32 = 30.0;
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
                count: 1,
                wide: None,
                tall: 120.0,
                made: Rc::new(move |_| Element::middle(Element::toned(told, Tone::Faint))),
                picks: None,
            }),
        );
    }

    let side = files.by.icon();
    let menu = menu_from(files, menus::of_what_is_chosen);
    let shown = Shown {
        listing: seen.listing.clone(),
        pictures: Rc::clone(&files.pictures),
        by: files.by.clone(),
        menu,
        now: ZonedDateTime::now(),
    };
    let (wide, tall) = match files.by.arranged {
        Arranged::Grid => (
            Some((side as f32 * 1.5).max(100.0)),
            side as f32 + AROUND + TWO_LINES * files.text.max(1.0),
        ),
        Arranged::List => (None, LINE * files.text.max(1.0)),
    };

    Element::scrolled(
        key,
        Element::Many(Many {
            count: seen.listing.order.len(),
            wide,
            tall,
            made: Rc::new(move |place| shown.element(place)),
            picks: Some(Picks {
                chosen: Rc::clone(&seen.listing.chosen),
                said: Rc::new(Message::Picked),
                menu: Some(menu_from(files, menus::of_the_folder)),
            }),
        }),
    )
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
        } else if entry.is_hidden {
            Tone::Faint
        } else {
            Tone::Plain
        };
        let bare = if entry.is_folder {
            Icon::Folder
        } else {
            Icon::File
        };

        match self.by.arranged {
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
                picture: self.picture_of(entry, 20),
                text: entry.shown.clone(),
                tone,
                columns: self.columns_of(entry),
                is_chosen,
                means: None,
                menu: Some(Rc::clone(&self.menu)),
            }),
        }
    }

    fn columns_of(&self, entry: &Entry) -> Vec<Column> {
        let kind = self
            .listing
            .folder
            .kinds
            .get(&entry.kind)
            .cloned()
            .unwrap_or_default();
        let told = [
            (
                if entry.is_folder || entry.is_broken {
                    String::new()
                } else {
                    sized(entry.size)
                },
                SIZE,
            ),
            (
                match (entry.is_broken, entry.is_link) {
                    (true, _) => "Broken link".to_owned(),
                    (false, true) => format!("Link to {}", kind.to_lowercase()),
                    (false, false) => kind,
                },
                KIND,
            ),
            (when(entry.changed, &self.now), CHANGED),
        ];

        told.into_iter()
            .map(|(text, wide)| Column { text, wide })
            .collect()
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

        preview.or_else(|| icon(&self.pictures, &entry.kind, side))
    }
}

fn icon(pictures: &Pictures, name: &str, side: u32) -> Option<Picture> {
    pictures.of(Wanted::Icon {
        name: name.to_owned(),
        side: side * FINER,
    })
}

fn foot(files: &Files) -> Element<Message> {
    let seen = files.shown();
    let chosen: Vec<&Entry> = seen.listing.chosen_entries().collect();
    let told = match chosen.as_slice() {
        [] if seen.asked.is_some() && seen.listing.folder.entries.is_empty() => {
            "Reading…".to_owned()
        }
        [] => counted(seen.listing.order.len()),
        [entry] if entry.is_folder => entry.shown.clone(),
        [entry] => format!("{}, {}", entry.shown, sized(entry.size)),
        several => {
            let size = several
                .iter()
                .filter(|entry| !entry.is_folder)
                .map(|entry| entry.size)
                .sum();

            format!("{} chosen, {}", several.len(), sized(size))
        }
    };
    let free = seen
        .listing
        .folder
        .space
        .filter(|space| space.whole > 0)
        .map(|space| format!("{} free", sized(space.free)))
        .unwrap_or_default();

    Element::row(vec![small(told), Element::Spread, small(free)])
}

pub fn arranging(files: &Files) -> Leaf<Message> {
    let by = &files.by;
    let arrange = |arranging| Message::Arrange(arranging);
    let choice = |name: &str, options, chosen| Element::Setting {
        name: name.to_owned(),
        about: String::new(),
        control: Setting::Choice { options, chosen },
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

fn heading(text: &str) -> Element<Message> {
    Element::Text(Text {
        text: text.to_owned(),
        size: Size::Small,
        tone: Tone::Faint,
        is_bold: true,
    })
}

fn small(text: String) -> Element<Message> {
    Element::Text(Text {
        text,
        size: Size::Small,
        tone: Tone::Faint,
        is_bold: false,
    })
}
