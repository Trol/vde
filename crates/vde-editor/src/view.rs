use std::{path::PathBuf, rc::Rc};

use vde_toolkit::{
    Afloat, Button, Drawn, Element, End, Leaf, Menus, OwnAsked, Plate, Rows, Sign, Text, Toggle,
    Tone, Typing, config,
    document::{Encoding, Ending, Indentation, Snapshot, TabStop},
    sheet::{Change, POINTS, Reach, Sheet as Page},
    syntax::Language,
    widgets::{Entry, Icon, Ink, Size},
};

use crate::{
    app::{Bar, Editor, Message, Sheet, State, Warning},
    recent::Lately,
};

pub const LANGUAGES: &str = "language";
pub const INDENTATION: &str = "indentation";
pub const ENDINGS: &str = "endings";
pub const GO_TO: &str = "go to a line";
pub const MORE: &str = "more";

pub fn of(editor: &Editor) -> Element<Message> {
    if editor.own.is_open() {
        return editor.own.view("Text Editor", settings);
    }

    if editor.is_at_the_start() {
        return start(editor);
    }

    let sheet = editor.sheet();
    let mut parts = Vec::new();

    if editor.closing == Some(editor.focused()) {
        parts.push(asks_to_save(sheet));
    }

    parts.extend(sheet.warning.as_ref().map(warns));

    match &sheet.state {
        State::Reading => parts.push(said("reading", "Reading…".to_owned(), None)),
        State::Refused(why) => parts.push(said(
            "refused",
            format!("{} cannot be opened: {why}", sheet.name()),
            Some(Element::button("Close", Message::CloseTheTab)),
        )),

        State::Ready => {
            parts.push(written(editor, sheet));
            parts.push(line());
            parts.push(status(editor, sheet));
        }
    }

    Element::stacked(parts)
}

fn settings(rows: &mut Rows<'_, Message>) {
    const WIDTHS: [(&str, u32); 3] = [("2", 2), ("4", 4), ("8", 8)];
    const KINDS: [(&str, bool); 2] = [("Spaces", true), ("Tabs", false)];

    let zoom = rows.sheet.now(|settings| &mut settings.editor).zoomed();
    let zoomed = |points: f64| {
        let zoom = (points / POINTS * f64::from(config::Editor::USUAL)).round() as u32;

        Change::by(move |settings| settings.editor.zoom = zoom)
    };
    let points = |zoom: u32| f64::from(zoom) / f64::from(config::Editor::USUAL) * POINTS;
    let reach = Reach {
        least: points(config::Editor::SMALLEST),
        most: points(config::Editor::LARGEST),
        ..Reach::OF_LETTERS
    };

    let undo = (zoom != config::Editor::USUAL).then(|| zoomed(POINTS));
    let text = vec![
        rows.fixed_font("Font"),
        Page::slid(("Size", ""), (points(zoom), reach), undo, zoomed),
        rows.sheet
            .switch("Wrap long lines", "", |settings| &mut settings.editor.wraps),
        rows.sheet.switch("Line numbers", "", |settings| {
            &mut settings.editor.is_numbered
        }),
    ];
    let indentation = vec![
        rows.sheet.choice(
            "Indent new files with",
            "Files keep what they are written with",
            &KINDS,
            |settings| &mut settings.editor.uses_spaces,
        ),
        rows.sheet
            .choice("Width of a tab", "", &WIDTHS, |settings| {
                &mut settings.editor.tab_width
            }),
    ];
    let around = vec![rows.font(), rows.text_size()];

    rows.sheet.group("The text you write", text);
    rows.sheet.group("Indentation", indentation);
    rows.sheet.group("Menus and buttons", around);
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

fn space(wide: f32) -> Element<Message> {
    Element::Drawn(Drawn {
        wide: Some(wide),
        tall: 1.0,
        draw: Rc::new(|_, _| {}),
    })
}

fn quiet(text: impl Into<String>, means: Option<Message>) -> Element<Message> {
    Element::Quiet {
        text: text.into(),
        means,
        is_small: true,
    }
}

fn bare(text: &str, means: Message) -> Element<Message> {
    Element::Quiet {
        text: text.to_owned(),
        means: Some(means),
        is_small: false,
    }
}

fn sign(icon: Icon, about: &str, means: Message) -> Element<Message> {
    let sign = Element::Sign(Sign {
        means: Some(means),
        ..Sign::of(icon)
    });

    if about.is_empty() {
        sign
    } else {
        sign.told(about)
    }
}

fn strip(row: Vec<Element<Message>>) -> Element<Message> {
    Element::Strip(Box::new(Element::row(row)))
}

fn asks_to_save(sheet: &Sheet) -> Element<Message> {
    strip(vec![
        Element::toned(
            format!("Save what was changed in {}?", sheet.name()),
            Tone::Warning,
        ),
        Element::Spread,
        bare("Do not close", Message::DoNotClose),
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
                bare("Keep what is here", Message::KeepWhatIsHere),
                button("Read it again", Message::Reload),
            ],
        ),
        Warning::Gone => (
            "This file is not there any more. Saving makes it again.".to_owned(),
            vec![button("Understood", Message::KeepWhatIsHere)],
        ),
        Warning::Overwrite => (
            "Not saved: somebody else changed the file.".to_owned(),
            vec![
                bare("Save over it", Message::SaveOver),
                button("Read it again", Message::Reload),
            ],
        ),
        Warning::NotSaved(why) => (
            format!("Not saved: {why}"),
            vec![
                bare("Save elsewhere", Message::SaveAs),
                button("Try again", Message::Save),
            ],
        ),
    };
    let sign = Element::Drawn(Drawn {
        wide: Some(16.0),
        tall: 16.0,
        draw: Rc::new(|rect, on| {
            let (colour, behind) = (on.wear.warning, on.wear.bar);

            on.icon_within(rect, 16.0, Icon::Warning, colour, behind);
        }),
    });

    let mut row = vec![sign, Element::text(told), Element::Spread];

    row.extend(offers);
    strip(row)
}

fn said(key: &str, text: String, offer: Option<Element<Message>>) -> Element<Message> {
    let mut parts = vec![Element::prose(text, Tone::Faint)];

    parts.extend(offer.map(|offer| Element::row(vec![offer, Element::Spread])));
    Element::scrolled(key, Element::around(24.0, 24.0, Element::column(parts)))
}

fn entry(icon: Icon, text: &str, key: &str, means: Message) -> Element<Message> {
    Element::Entry(Entry {
        means,
        icon,
        text: text.to_owned(),
        about: String::new(),
        chords: (!key.is_empty())
            .then(|| key.to_owned())
            .into_iter()
            .collect(),
        marked: None,
    })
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

fn written(editor: &Editor, sheet: &Sheet) -> Element<Message> {
    const FROM_THE_RIGHT: f32 = 16.0;
    const FROM_ABOVE: f32 = 8.0;

    let text = text(editor, sheet);
    let Bar::Find { replaces } = editor.bar else {
        return text;
    };

    text.under(vec![Afloat {
        place: Rc::new(|over, (width, _), measure| {
            (
                over.right() - width - measure.of(FROM_THE_RIGHT),
                over.y + measure.of(FROM_ABOVE),
            )
        }),
        inner: find_card(editor, replaces),
    }])
}

fn typing(
    key: String,
    text: &str,
    unless_typed: &str,
    takes_the_keys: bool,
    typed: fn(String) -> Message,
    entered: Message,
) -> Typing<Message> {
    Typing {
        key,
        text: text.to_owned(),
        unless_typed: unless_typed.to_owned(),
        icon: None,
        takes_the_keys,
        is_wide: true,
        selects: Some(text.len()),
        typed: Rc::new(typed),
        entered: Some(entered),
    }
}

fn tally_of(editor: &Editor) -> String {
    let finding = &editor.finding;

    match finding.tally {
        _ if finding.sought.is_empty() => String::new(),
        None => "…".to_owned(),
        Some(tally) if tally.count == 0 => "Not found".to_owned(),
        Some(tally) => match tally.place {
            Some(place) => format!("{place} of {}", tally.count),
            None => format!("{} found", tally.count),
        },
    }
}

fn find_card(editor: &Editor, replaces: bool) -> Element<Message> {
    const WIDE: f32 = 432.0;
    const FIELD: f32 = 208.0;
    const TALLY: f32 = 58.0;
    const TURN: f32 = 28.0;

    let finding = &editor.finding;
    let tally = tally_of(editor);
    let toggles = vec![
        Toggle {
            text: "Aa".to_owned(),
            is_underlined: false,
            is_on: finding.matches_case,
            told: "Match upper and lower case".to_owned(),
            means: Message::MatchCase(!finding.matches_case),
        },
        Toggle {
            text: "ab".to_owned(),
            is_underlined: true,
            is_on: finding.whole_words,
            told: "Whole words only".to_owned(),
            means: Message::WholeWords(!finding.whole_words),
        },
    ];
    let turn = if replaces { Icon::Down } else { Icon::Right };
    let sought = typing(
        format!("find-{}", finding.number),
        &finding.sought,
        "Find",
        true,
        Message::Seek,
        Message::FindNext,
    );
    let counted = Element::Drawn(Drawn {
        wide: Some(TALLY),
        tall: 20.0,
        draw: Rc::new(move |rect, on| {
            let ink = Ink::of(on.wear.faint, on.wear.raised).sized(Size::Small);

            on.middle(rect, &tally, ink);
        }),
    });

    let mut rows = vec![Element::around(
        0.0,
        1.0,
        Element::row(vec![
            sign(turn, "Replace", Message::Replaces(!replaces)),
            Element::at_most(FIELD, Element::Toggled(sought, toggles)),
            counted,
            sign(Icon::Above, "The one before", Message::FindPrevious),
            sign(Icon::Below, "The next one", Message::FindNext),
            sign(Icon::Close, "Close", Message::Dismiss),
        ]),
    )];

    if replaces {
        let with = typing(
            format!("with-{}", finding.number),
            &finding.with,
            "Replace with",
            false,
            Message::With,
            Message::ReplaceOne,
        );

        rows.push(Element::around(
            0.0,
            1.0,
            Element::row(vec![
                space(TURN),
                Element::at_most(FIELD, Element::Typing(with)),
                Element::button("Replace", Message::ReplaceOne),
                Element::button("All", Message::ReplaceEverywhere).told("Replace all"),
            ]),
        ));
    }

    Element::Floating(WIDE, Box::new(Element::close(rows)))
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
    const BESIDE: f32 = 6.0;
    const ABOVE: f32 = 2.0;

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
    let raising = |text: String, about: &str, leaf| quiet(text, None).raises(leaf).told(about);

    Element::around(
        BESIDE,
        ABOVE,
        Element::row(vec![
            raising(place, "Go to a line", GO_TO),
            Element::Spread,
            quiet(encoding, None),
            raising(
                indentation_told(document.indentation()),
                "Tabs or spaces",
                INDENTATION,
            ),
            raising(
                ending_told(document.ending()).to_owned(),
                "Line endings",
                ENDINGS,
            ),
            raising(sheet.language().name().to_owned(), "Language", LANGUAGES),
            quiet(
                format!("{} %", editor.choice.zoomed()),
                Some(Message::UsualZoom),
            )
            .told("Text of the usual size"),
        ]),
    )
}

fn start(editor: &Editor) -> Element<Message> {
    const PICTURE: f32 = 56.0;
    const LIST: f32 = 420.0;

    let centred = Element::middle;
    let keyed = |icon, text: &str, key: &str, is_main, means| {
        Element::Keyed(
            key.to_owned(),
            Box::new(Element::Button(Button {
                text: text.to_owned(),
                icon: Some(icon),
                is_main,
                means: Some(means),
            })),
        )
    };
    let mut parts = vec![Element::Spread];

    if let Some(picture) = editor.big_icon.clone() {
        parts.push(centred(Element::Picture(picture, PICTURE)));
        parts.push(Element::gap(12.0));
    }

    parts.extend([
        centred(Element::Text(Text {
            text: "Nothing open yet".to_owned(),
            size: Size::Large,
            is_bold: true,
            tone: Tone::Plain,
        })),
        Element::gap(2.0),
        centred(Element::toned(
            "Open a file, start a new one, or drop a file here.",
            Tone::Faint,
        )),
        Element::gap(16.0),
        centred(Element::row(vec![
            keyed(
                Icon::FolderOpen,
                "Open a file",
                "Ctrl+O",
                true,
                Message::Open,
            ),
            keyed(Icon::Plus, "New text", "Ctrl+N", false, Message::New),
        ])),
    ]);

    if !editor.lately.is_empty() {
        let mut lately = vec![Element::around(12.0, 0.0, Element::label("Recent"))];

        lately.extend(
            editor
                .lately
                .iter()
                .map(|file| lately_row(file, Message::OpenLately)),
        );
        parts.extend([
            Element::gap(22.0),
            Element::row(vec![
                Element::Spread,
                Element::at_most(LIST, Element::stacked(lately)),
                Element::Spread,
            ]),
        ]);
    }

    parts.push(Element::Spread);

    Element::stacked(vec![Element::scrolled("start", Element::stacked(parts))])
        .takes(Message::Dropped)
}

fn lately_row(file: &Lately, means: impl Fn(PathBuf) -> Message) -> Element<Message> {
    Element::Plate(Plate {
        picture: file.picture.clone(),
        about: file.folder.clone(),
        end: End::Told(file.when.clone()),
        means: Some(means(file.path.clone())),
        ..Plate::of(Icon::Page, file.name.clone())
    })
}

fn more(editor: &Editor) -> Element<Message> {
    let is_at_the_start = editor.is_at_the_start();
    let from_it = |icon, text: &str, key: &str, means| {
        entry(icon, text, key, Message::FromTheMenu(Box::new(means)))
    };
    let mut all = vec![
        from_it(Icon::Plus, "New text", "Ctrl+N", Message::New),
        from_it(Icon::FolderOpen, "Open a file…", "Ctrl+O", Message::Open),
        from_it(
            Icon::Clock,
            "Open recent",
            Entry::<Message>::LEADS_ON,
            Message::ShowLately,
        ),
    ];

    if !is_at_the_start {
        all.extend([
            from_it(Icon::Save, "Save", "Ctrl+S", Message::Save),
            from_it(
                Icon::SaveAs,
                "Save under another name…",
                "Ctrl+Shift+S",
                Message::SaveAs,
            ),
            Element::Rule,
            from_it(Icon::Undo, "Undo", "Ctrl+Z", Message::Undo),
            from_it(Icon::Redo, "Redo", "Ctrl+Shift+Z", Message::Redo),
            Element::Rule,
            from_it(Icon::Search, "Find and replace", "Ctrl+H", Message::Replace),
            from_it(Icon::Bend, "Go to a line", "Ctrl+L", Message::GoTo),
        ]);
    }

    all.extend([
        Element::Rule,
        from_it(Icon::Settings, "Settings", "Ctrl+,", OwnAsked::Open.into()),
        from_it(
            Icon::Command,
            "All commands",
            "Ctrl+Shift+P",
            Message::AllTheCommands,
        ),
        from_it(Icon::Info, "About Text Editor", "", Message::About),
    ]);

    Element::around(0.0, 0.0, Element::stacked(all))
}

fn lately_list(editor: &Editor) -> Element<Message> {
    let back = entry(
        Icon::Left,
        "Open recent",
        "",
        Message::FromTheMenu(Box::new(Message::ShowTheMenu)),
    );
    let mut all = vec![back, Element::Rule];

    if editor.lately.is_empty() {
        all.push(Element::around(
            9.0,
            4.0,
            Element::toned("Nothing was opened lately", Tone::Faint),
        ));
    }

    all.extend(editor.lately.iter().map(|file| {
        lately_row(file, |path| {
            Message::FromTheMenu(Box::new(Message::OpenLately(path)))
        })
    }));

    Element::around(0.0, 0.0, Element::stacked(all))
}

fn go_to(editor: &Editor) -> Element<Message> {
    const FIELD: f32 = 180.0;

    let line = typing(
        format!("line-{}", editor.finding.number),
        &editor.typed_line,
        "Line",
        true,
        Message::Line,
        Message::GoThere,
    );

    Element::around(
        2.0,
        2.0,
        Element::close(vec![
            Element::row(vec![
                Element::at_most(FIELD, Element::Typing(line)),
                Element::main_button("Go", Message::GoThere),
            ]),
            Element::around(
                6.0,
                3.0,
                Element::Text(Text {
                    text: "A line, or line:column".to_owned(),
                    size: Size::Small,
                    tone: Tone::Faint,
                    is_bold: false,
                }),
            ),
        ]),
    )
}

fn choice(text: impl Into<String>, is_chosen: bool, means: Message) -> Element<Message> {
    let icon = if is_chosen { Icon::Check } else { Icon::Blank };

    Element::Entry(Entry {
        means,
        icon,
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
    let sheet = editor.sheet();
    let chosen = sheet.chosen;
    let search = Element::Typing(Typing {
        key: "sought language".to_owned(),
        text: editor.sought_language.clone(),
        unless_typed: format!("Search {} languages", Language::ALL.len() + 1),
        icon: Some(Icon::Search),
        takes_the_keys: true,
        is_wide: true,
        selects: None,
        typed: Rc::new(Message::SeekLanguage),
        entered: Some(Message::ChooseTheFirstFound),
    });
    let mut found = Vec::new();

    for (name, language) in languages_found(&editor.sought_language) {
        let means = Message::Choose(language);

        if language.is_some() {
            found.push(choice(name, chosen == language, means));
        } else {
            let icon = if chosen.is_none() {
                Icon::Check
            } else {
                Icon::Blank
            };

            found.push(entry(icon, name, sheet.guessed.name(), means));
            found.push(Element::Rule);
        }
    }

    Element::column(vec![
        search,
        Element::scrolled("languages", Element::stacked(found)),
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
    const TALLEST: f32 = 420.0;
    const TALLEST_MENU: f32 = 580.0;
    const TALLEST_LANGUAGES: f32 = 336.0;

    let (view, wide, tallest) = match name {
        LANGUAGES => (language_list(editor), 220.0, TALLEST_LANGUAGES),
        INDENTATION => (indentation_list(editor.sheet()), 210.0, TALLEST),
        ENDINGS => (ending_list(editor.sheet()), 210.0, TALLEST),
        GO_TO => (go_to(editor), 244.0, TALLEST),
        MORE if editor.shows_lately => (lately_list(editor), 324.0, TALLEST_MENU),
        MORE => (more(editor), 324.0, TALLEST_MENU),
        _ => return None,
    };

    Some(Leaf {
        view,
        wide,
        tallest,
    })
}
