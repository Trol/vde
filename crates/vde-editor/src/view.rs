use std::rc::Rc;

use vde_toolkit::{
    Button, Drawn, Element, Leaf, Menus, Sign, Tone, Typing,
    document::{Encoding, Ending, Indentation, Snapshot, TabStop},
    syntax::Language,
    widgets::{Entry, Icon},
};

use crate::app::{Bar, Editor, Message, Sheet, State, Warning};

pub const LANGUAGES: &str = "language";
pub const INDENTATION: &str = "indentation";
pub const ENDINGS: &str = "endings";
const BESIDE: f32 = 8.0;
const ABOVE: f32 = 5.0;

pub fn of(editor: &Editor) -> Element<Message> {
    let sheet = editor.sheet();
    let mut parts = vec![toolbar(editor), line()];

    if editor.closing == Some(editor.focused()) {
        parts.push(asks_to_save(sheet));
    }

    parts.extend(sheet.warning.as_ref().map(warns));

    match &editor.bar {
        Bar::None => {}
        Bar::Find { replaces } => parts.extend(find_bar(editor, *replaces)),
        Bar::GoTo(typed) => parts.push(go_to_bar(editor, typed)),
    }

    match &sheet.state {
        State::Reading => parts.push(said("reading", "Reading…".to_owned(), None)),
        State::Refused(why) => parts.push(said(
            "refused",
            format!("{} cannot be opened: {why}", sheet.name()),
            Some(Element::button("Close", Message::CloseTheTab)),
        )),
        State::Ready => {
            parts.push(text(editor, sheet));
            parts.push(line());
            parts.push(status(editor, sheet));
        }
    }

    Element::stacked(parts)
}

fn padded(row: Vec<Element<Message>>) -> Element<Message> {
    Element::around(BESIDE, ABOVE, Element::row(row))
}

fn line() -> Element<Message> {
    Element::Drawn(Drawn {
        wide: None,
        tall: 1.0,
        draw: Rc::new(|rect, on| {
            let colour = on.wear.line;

            on.fill(rect, colour, 0.0);
        }),
    })
}

fn sign(icon: Icon, text: &str, about: &str, means: Option<Message>) -> Element<Message> {
    let sign = Element::Sign(Sign {
        text: text.to_owned(),
        tone: if means.is_some() {
            Tone::Plain
        } else {
            Tone::Faint
        },
        means,
        ..Sign::of(icon)
    });

    if about.is_empty() {
        sign
    } else {
        sign.told(about)
    }
}

fn toolbar(editor: &Editor) -> Element<Message> {
    let sheet = editor.sheet();
    let is_ready = sheet.state == State::Ready;
    let ready = |message| is_ready.then_some(message);
    let document = &sheet.document;
    let choice = editor.choice;
    let options: Menus<Message> = Rc::new(move || {
        let entry = |icon, text: &str, means| Entry {
            means,
            icon,
            text: text.to_owned(),
            about: String::new(),
            chords: Vec::new(),
            marked: None,
        };
        let ticked = |is_on: bool| if is_on { Icon::Check } else { Icon::Blank };

        vec![
            vec![
                entry(
                    ticked(choice.wraps),
                    "Wrap long lines",
                    Message::Wrap(!choice.wraps),
                ),
                entry(
                    ticked(choice.is_numbered),
                    "Line numbers",
                    Message::Numbers(!choice.is_numbered),
                ),
            ],
            vec![
                entry(Icon::Plus, "Larger text", Message::Zoom(1)),
                entry(Icon::Minus, "Smaller text", Message::Zoom(-1)),
                entry(Icon::Font, "Usual size", Message::UsualZoom),
            ],
            vec![
                entry(Icon::Code, "Choose the language", Message::Raise(LANGUAGES)),
                entry(Icon::Page, "Save under another name", Message::SaveAs),
                entry(Icon::Pencil, "Find and replace", Message::Replace),
                entry(Icon::Rows, "Go to a line", Message::GoTo),
            ],
        ]
    });

    padded(vec![
        sign(Icon::Open, "Open", "Ctrl+O", Some(Message::Open)),
        sign(Icon::Plus, "New", "Ctrl+N", Some(Message::New)),
        sign(Icon::Check, "Save", "Ctrl+S", ready(Message::Save)),
        sign(
            Icon::Undo,
            "",
            "Undo",
            ready(Message::Undo).filter(|_| document.can_undo()),
        ),
        sign(
            Icon::Restart,
            "",
            "Redo",
            ready(Message::Redo).filter(|_| document.can_redo()),
        ),
        Element::Spread,
        sign(Icon::Search, "", "Find", ready(Message::Find)),
        Element::Sign(Sign {
            menu: Some(options),
            ..Sign::of(Icon::Sliders)
        })
        .told("View and more"),
    ])
}

fn asks_to_save(sheet: &Sheet) -> Element<Message> {
    padded(vec![
        Element::toned(
            format!("Save what was changed in {}?", sheet.name()),
            Tone::Warning,
        ),
        Element::Spread,
        Element::button("Do not close", Message::DoNotClose),
        Element::button("Close without saving", Message::CloseWithoutSaving),
        Element::main_button("Save", Message::SaveAndClose),
    ])
}

fn warns(warning: &Warning) -> Element<Message> {
    let button = |text: &str, means| Element::button(text, means);
    let (told, offers) = match warning {
        Warning::Changed(_) => (
            "Somebody else changed this file.".to_owned(),
            vec![
                button("Read it again", Message::Reload),
                button("Keep what is here", Message::KeepWhatIsHere),
            ],
        ),
        Warning::Gone => (
            "This file is not there any more. Saving makes it again.".to_owned(),
            vec![button("Understood", Message::KeepWhatIsHere)],
        ),
        Warning::Overwrite => (
            "Not saved: somebody else changed the file.".to_owned(),
            vec![
                button("Read it again", Message::Reload),
                button("Save over it", Message::SaveOver),
            ],
        ),
        Warning::NotSaved(why) => (
            format!("Not saved: {why}"),
            vec![
                button("Save elsewhere", Message::SaveAs),
                button("Try again", Message::Save),
            ],
        ),
    };
    let mut row = vec![Element::toned(told, Tone::Warning), Element::Spread];

    row.extend(offers);
    padded(row)
}

fn typing(
    key: String,
    text: &str,
    unless_typed: &str,
    takes_the_keys: bool,
    typed: fn(String) -> Message,
    entered: Message,
) -> Element<Message> {
    Element::Typing(Typing {
        key,
        text: text.to_owned(),
        unless_typed: unless_typed.to_owned(),
        icon: None,
        takes_the_keys,
        is_wide: true,
        selects: Some(text.len()),
        typed: Rc::new(typed),
        entered: Some(entered),
    })
}

fn find_bar(editor: &Editor, replaces: bool) -> Vec<Element<Message>> {
    let finding = &editor.finding;
    let tally = match finding.tally {
        _ if finding.sought.is_empty() => String::new(),
        None => "…".to_owned(),
        Some(tally) if tally.count == 0 => "Not found".to_owned(),
        Some(tally) => match tally.place {
            Some(place) => format!("{place} of {}", tally.count),
            None => format!("{} found", tally.count),
        },
    };
    let mut rows = vec![padded(vec![
        typing(
            format!("find-{}", finding.number),
            &finding.sought,
            "Find",
            true,
            Message::Seek,
            Message::FindNext,
        ),
        Element::toned(tally, Tone::Faint),
        Element::icon(Icon::Up, Some(Message::FindPrevious)).told("The one before"),
        Element::icon(Icon::Down, Some(Message::FindNext)).told("The next one"),
        Element::Button(Button {
            text: "Aa".to_owned(),
            icon: None,
            is_main: finding.matches_case,
            means: Some(Message::MatchCase(!finding.matches_case)),
        })
        .told("Match upper and lower case"),
        Element::icon(Icon::Close, Some(Message::Dismiss)),
    ])];

    if replaces {
        rows.push(padded(vec![
            typing(
                format!("with-{}", finding.number),
                &finding.with,
                "Replace with",
                false,
                Message::With,
                Message::ReplaceOne,
            ),
            Element::button("Replace", Message::ReplaceOne),
            Element::button("Replace all", Message::ReplaceEverywhere),
        ]));
    }

    rows
}

fn go_to_bar(editor: &Editor, typed: &str) -> Element<Message> {
    padded(vec![
        typing(
            format!("line-{}", editor.finding.number),
            typed,
            "Line, or line:column",
            true,
            Message::Line,
            Message::GoThere,
        ),
        Element::button("Go", Message::GoThere),
        Element::icon(Icon::Close, Some(Message::Dismiss)),
    ])
}

fn said(key: &str, text: String, offer: Option<Element<Message>>) -> Element<Message> {
    let mut parts = vec![Element::prose(text, Tone::Faint)];

    parts.extend(offer.map(|offer| Element::row(vec![offer, Element::Spread])));
    Element::scrolled(key, Element::around(24.0, 24.0, Element::column(parts)))
}

fn context_menu(snapshot: &Snapshot, sheet: &Sheet) -> Menus<Message> {
    let is_chosen = !snapshot.selection.is_empty();
    let (can_undo, can_redo) = (sheet.document.can_undo(), sheet.document.can_redo());

    Rc::new(move || {
        let entry = |icon, text: &str, means| Entry {
            means,
            icon,
            text: text.to_owned(),
            about: String::new(),
            chords: Vec::new(),
            marked: None,
        };
        let mut history = Vec::new();
        let mut clipboard = Vec::new();

        if can_undo {
            history.push(entry(Icon::Undo, "Undo", Message::Undo));
        }

        if can_redo {
            history.push(entry(Icon::Restart, "Redo", Message::Redo));
        }

        if is_chosen {
            clipboard.push(entry(Icon::Scissors, "Cut", Message::Cut));
            clipboard.push(entry(Icon::Copy, "Copy", Message::Copy));
        }

        clipboard.push(entry(Icon::Paste, "Paste", Message::Paste));

        vec![
            history,
            clipboard,
            vec![entry(Icon::List, "Select all", Message::SelectAll)],
        ]
        .into_iter()
        .filter(|group| !group.is_empty())
        .collect()
    })
}

fn text(editor: &Editor, sheet: &Sheet) -> Element<Message> {
    let tab = editor.focused();
    let snapshot = sheet.document.snapshot();
    let menu = context_menu(&snapshot, sheet);
    let key = format!("text-{tab:?}");
    let mut element = Element::editor(key, snapshot, move |action| Message::Edit(tab, action));

    if let Element::Editor(shown) = &mut element {
        shown.wraps = editor.choice.wraps;
        shown.is_numbered = editor.choice.is_numbered;
        shown.share = editor.choice.zoomed() as f32 / 100.0;
        shown.marked = editor.needle();
        shown.colouring = sheet.colouring.clone();
        shown.zoomed = Some(Rc::new(|notches: i32| Message::Zoom(-notches)));
        shown.menu = Some(menu);
    }

    element.takes(Message::Dropped)
}

fn raising(text: impl Into<String>, about: &str, leaf: &'static str) -> Element<Message> {
    Element::Button(Button {
        text: text.into(),
        icon: None,
        is_main: false,
        means: None,
    })
    .raises(leaf)
    .told(about)
}

fn indentation_told(indentation: Indentation) -> String {
    let kind = if indentation.uses_spaces {
        "Spaces"
    } else {
        "Tabs"
    };

    format!("{kind}: {}", indentation.stop.columns())
}

const fn ending_told(ending: Ending) -> &'static str {
    match ending {
        Ending::Lf => "LF",
        Ending::CrLf => "CRLF",
        Ending::Cr => "CR",
    }
}

fn status(editor: &Editor, sheet: &Sheet) -> Element<Message> {
    let document = &sheet.document;
    let text = document.text();
    let head = document.selection().head;
    let place = format!(
        "Line {}, column {}",
        text.line_of(head) + 1,
        text.column_of(head) + 1
    );
    let encoding = match sheet.format.encoding {
        Encoding::Utf8 { has_a_mark: false } => "UTF-8",
        Encoding::Utf8 { has_a_mark: true } => "UTF-8 with BOM",
        Encoding::Utf16 { is_big: false } => "UTF-16 LE",
        Encoding::Utf16 { is_big: true } => "UTF-16 BE",
    };
    let is_numbered = editor.choice.is_numbered;
    let numbers = Element::Sign(Sign {
        tone: if is_numbered {
            Tone::Accent
        } else {
            Tone::Faint
        },
        means: Some(Message::Numbers(!is_numbered)),
        ..Sign::of(Icon::Rows)
    })
    .told("Line numbers");

    Element::around(
        BESIDE + 4.0,
        ABOVE,
        Element::row(vec![
            Element::link(place, Message::GoTo),
            Element::Spread,
            Element::toned(encoding, Tone::Faint),
            raising(
                indentation_told(document.indentation()),
                "Tabs or spaces",
                INDENTATION,
            ),
            raising(ending_told(document.ending()), "Line endings", ENDINGS),
            raising(sheet.language().name(), "Language", LANGUAGES),
            numbers,
            Element::link(format!("{} %", editor.choice.zoomed()), Message::UsualZoom),
        ]),
    )
}

fn choice(text: impl Into<String>, is_chosen: bool, means: Message) -> Element<Message> {
    Element::Entry(Entry {
        means,
        icon: if is_chosen { Icon::Check } else { Icon::Blank },
        text: text.into(),
        about: String::new(),
        chords: Vec::new(),
        marked: None,
    })
}

pub fn languages_found(sought: &str) -> Vec<(&'static str, Option<Language>)> {
    let sought = sought.trim().to_lowercase();
    let all = [
        ("Automatic", None),
        (Language::Plain.name(), Some(Language::Plain)),
    ]
    .into_iter()
    .chain(Language::ALL.map(|language| (language.name(), Some(language))));
    let (first, then): (Vec<_>, Vec<_>) = all
        .filter(|(name, _)| name.to_lowercase().contains(&sought))
        .partition(|(name, _)| name.to_lowercase().starts_with(&sought));

    first.into_iter().chain(then).collect()
}

fn language_list(editor: &Editor) -> Element<Message> {
    let chosen = editor.sheet().chosen;
    let search = Element::Typing(Typing {
        key: "sought language".to_owned(),
        text: editor.sought_language.clone(),
        unless_typed: "Search".to_owned(),
        icon: Some(Icon::Search),
        takes_the_keys: true,
        is_wide: true,
        selects: None,
        typed: Rc::new(Message::SeekLanguage),
        entered: Some(Message::ChooseTheFirstFound),
    });
    let found = languages_found(&editor.sought_language)
        .into_iter()
        .map(|(name, language)| choice(name, chosen == language, Message::Choose(language)))
        .collect();

    Element::column(vec![
        search,
        Element::scrolled("languages", Element::column(found)),
    ])
}

fn indentation_list(sheet: &Sheet) -> Element<Message> {
    let now = sheet.document.indentation();
    let kinds = [("Tabs", false), ("Spaces", true)].map(|(name, uses_spaces)| {
        let means = Message::IndentBy(Indentation { uses_spaces, ..now });

        choice(name, now.uses_spaces == uses_spaces, means)
    });
    let widths = TabStop::ALL.map(|stop| {
        let means = Message::IndentBy(Indentation { stop, ..now });

        choice(format!("Width {}", stop.columns()), now.stop == stop, means)
    });

    Element::column(
        kinds
            .into_iter()
            .chain([Element::Rule])
            .chain(widths)
            .collect(),
    )
}

fn ending_list(sheet: &Sheet) -> Element<Message> {
    let now = sheet.document.ending();
    let endings = [
        ("LF, as on Linux", Ending::Lf),
        ("CRLF, as on Windows", Ending::CrLf),
    ];

    Element::column(
        endings
            .map(|(name, ending)| choice(name, now == ending, Message::EndLines(ending)))
            .into(),
    )
}

pub fn leaf(editor: &Editor, name: &str) -> Option<Leaf<Message>> {
    const WIDE: f32 = 210.0;
    const TALLEST: f32 = 420.0;

    let view = match name {
        LANGUAGES => language_list(editor),
        INDENTATION => indentation_list(editor.sheet()),
        ENDINGS => ending_list(editor.sheet()),
        _ => return None,
    };

    Some(Leaf {
        view,
        wide: WIDE,
        tallest: TALLEST,
    })
}
