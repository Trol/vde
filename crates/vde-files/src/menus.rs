use std::{path::PathBuf, rc::Rc, sync::Arc};

use vde_programs::{FOLDER, Mimes, Openers};
use vde_shares::Joined;
use vde_status::{Drive, Make};
use vde_toolkit::{
    Pick,
    config::{self, Arranged, Sorted},
    widgets::{Entry, Icon},
};
use vde_work::{Work, is_a_bin};

use crate::{
    doing::{Deed, Naming},
    files::{Arranging, Files, Message},
    places::Places,
    plugged::Plug,
    seen::Listing,
    shares::{Net, is_let_go_here},
    view,
};

pub type Menu = Vec<Vec<Entry<Message>>>;

#[derive(Clone)]
pub struct Around {
    listing: Listing,
    by: config::Files,
    openers: Arc<Openers>,
    mimes: Arc<Mimes>,
    places: Rc<Places>,
}

pub const SORTED: [(&str, Sorted); 4] = [
    ("Name", Sorted::Name),
    ("Kind", Sorted::Kind),
    ("Size", Sorted::Size),
    ("Changed", Sorted::Changed),
];

impl Around {
    pub fn of(files: &Files) -> Self {
        Self {
            listing: files.shown().listing.clone(),
            by: files.by.clone(),
            openers: Arc::clone(&files.openers),
            mimes: Arc::clone(&files.mimes),
            places: Rc::clone(&files.places),
        }
    }
}

pub fn of_what_is_chosen(files: &Around) -> Menu {
    const PROGRAMS: usize = 3;

    let paths = files.listing.chosen_paths();
    let folder = match paths.as_slice() {
        [path] if files.listing.kind_of(path, &files.mimes) == FOLDER => Some(path.clone()),
        _ => None,
    };
    let first = files.listing.chosen.items().next().unwrap_or_default();
    let mut opened = vec![entry(
        Icon::Open,
        "Open",
        Message::Picked(Pick::Open(first)),
    )];

    if let Some(folder) = &folder {
        opened.push(entry(
            Icon::Plus,
            "Open in a new tab",
            Message::GoInATab(folder.clone()),
        ));
    }

    if let Some(first) = paths.first() {
        let kind = files.listing.kind_of(first, &files.mimes);
        let programs = files.openers.of(&kind, &files.mimes);
        let own = usize::from(kind != FOLDER);

        opened.extend(programs.iter().skip(own).take(PROGRAMS).map(|program| {
            entry(
                Icon::Arrow,
                &format!("Open with {}", program.name),
                Message::OpenWith(program.id.clone(), paths.clone()),
            )
        }));
        opened.push(entry(
            Icon::Search,
            "Open with another program…",
            Message::ChooseAProgram(paths.clone()),
        ));
    }

    let does = |icon, text: &str, deed| entry(icon, text, Message::Do(deed));

    if is_a_bin(&files.listing.folder.path) {
        return vec![
            vec![does(
                Icon::Undo,
                "Put back",
                Deed::Start(Work::PutBack(paths)),
            )],
            vec![does(Icon::Trash, "Delete for good…", Deed::Delete)],
        ];
    }

    let mut changed = vec![
        does(Icon::Scissors, "Cut", Deed::Take(true)),
        does(Icon::Copy, "Copy", Deed::Take(false)),
    ];

    if let [path] = paths.as_slice() {
        changed.push(does(
            Icon::Pencil,
            "Give it another name…",
            Deed::Name(Naming::Anew(path.clone())),
        ));
    }

    changed.push(does(Icon::Trash, "Move to the bin", Deed::ThrowAway));

    let told_about = paths.clone();
    let mut kept = vec![entry(
        Icon::Copy,
        if paths.len() > 1 {
            "Copy the paths"
        } else {
            "Copy the path"
        },
        Message::CopyThePaths(paths),
    )];

    let about = does(Icon::Look, "Properties", Deed::TellAbout(told_about));

    kept.extend(folder.map(|folder| favourite(files, folder)));

    vec![opened, changed, kept, vec![about]]
}

pub fn of_the_folder(files: &Around) -> Menu {
    let by = &files.by;
    let arrange = |is_so: bool, icon, text: &str, arranging| {
        entry(
            if is_so { Icon::Check } else { icon },
            text,
            Message::Arrange(arranging),
        )
    };

    let sorted = SORTED.into_iter().map(|(name, sorted)| {
        arrange(
            by.sorted == sorted,
            Icon::Rows,
            &format!("Sort by {}", name.to_lowercase()),
            Arranging::By(sorted),
        )
    });
    let path = files.listing.folder.path.clone();

    let made = if is_a_bin(&path) {
        vec![entry(
            Icon::Trash,
            "Empty the bin…",
            Message::Do(Deed::EmptyTheBin),
        )]
    } else {
        vec![
            entry(
                Icon::Folder,
                "New folder…",
                Message::Do(Deed::Name(Naming::AFolder)),
            ),
            entry(
                Icon::File,
                "New file…",
                Message::Do(Deed::Name(Naming::AFile)),
            ),
            entry(Icon::Paste, "Paste", Message::Do(Deed::Paste)),
        ]
    };

    vec![
        made,
        vec![
            entry(Icon::Plus, "New tab", Message::NewTab),
            entry(
                Icon::Copy,
                "Copy the path of this folder",
                Message::CopyThePaths(vec![path.clone()]),
            ),
            favourite(files, path.clone()),
        ],
        sorted.collect(),
        vec![
            arrange(
                by.arranged == Arranged::Grid,
                Icon::Grid,
                "Icons",
                Arranging::As(Arranged::Grid),
            ),
            arrange(
                by.arranged == Arranged::List,
                Icon::Rows,
                "A list",
                Arranging::As(Arranged::List),
            ),
            arrange(
                by.shows_hidden,
                Icon::Look,
                "Hidden files",
                Arranging::Hidden(!by.shows_hidden),
            ),
            entry(
                Icon::Settings,
                "How files are shown…",
                Message::Raise(view::ARRANGING),
            ),
        ],
        vec![entry(
            Icon::Look,
            "Properties",
            Message::Do(Deed::TellAbout(vec![path])),
        )],
    ]
}

pub fn of_a_place(path: PathBuf, is_a_favourite: bool) -> Menu {
    let opened = vec![
        entry(Icon::Open, "Open", Message::Go(path.clone())),
        entry(
            Icon::Plus,
            "Open in a new tab",
            Message::GoInATab(path.clone()),
        ),
    ];
    let kept = is_a_favourite.then(|| {
        vec![entry(
            Icon::Close,
            "Take from the favourites",
            Message::Keep(path, false),
        )]
    });

    std::iter::once(opened).chain(kept).collect()
}

pub fn of_a_drive(drive: &Drive) -> Menu {
    let plug = |icon, text: &str, plug| entry(icon, text, Message::Plug(plug));
    let mut opened = vec![plug(Icon::Open, "Open", Plug::Open(drive.clone()))];

    opened.extend(
        drive
            .at
            .clone()
            .map(|at| entry(Icon::Plus, "Open in a new tab", Message::GoInATab(at))),
    );

    let let_go = drive.can_be_let_go().then(|| {
        vec![plug(
            Icon::Eject,
            if drive.make == Make::BuiltIn {
                "Let it go"
            } else {
                "Take it out safely"
            },
            Plug::LetGo(drive.clone()),
        )]
    });

    std::iter::once(opened).chain(let_go).collect()
}

pub fn of_a_share(share: &Joined) -> Menu {
    let opened = vec![
        entry(Icon::Open, "Open", Message::Go(share.at.clone())),
        entry(
            Icon::Plus,
            "Open in a new tab",
            Message::GoInATab(share.at.clone()),
        ),
    ];
    let let_go = is_let_go_here(share).then(|| {
        vec![entry(
            Icon::Eject,
            "Let it go",
            Message::Net(Net::LetGo(share.at.clone())),
        )]
    });

    std::iter::once(opened).chain(let_go).collect()
}

fn favourite(files: &Around, folder: PathBuf) -> Entry<Message> {
    let is_kept = files.places.is_a_favourite(&folder);
    let (icon, text) = if is_kept {
        (Icon::Close, "Take from the favourites")
    } else {
        (Icon::Heart, "Add to the favourites")
    };

    entry(icon, text, Message::Keep(folder, !is_kept))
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
