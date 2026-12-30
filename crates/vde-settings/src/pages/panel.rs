use vde_config::{Buttons, Hours, Panel, Part};
use vde_core::Edge;
use vde_toolkit::{Element, Setting, widgets::Icon};

use crate::{
    SettingsApp,
    sheet::{Change, Reach, Row, Sheet},
};

const PARTS: [(Part, &str, &str); 8] = [
    (Part::Start, "Start button", ""),
    (
        Part::Desks,
        "Desktops",
        "The numbers 1, 2, 3, 4, to go to one",
    ),
    (Part::Windows, "Windows", "And the programs you pinned"),
    (
        Part::Space,
        "Room between",
        "Pushes what comes after it to the end",
    ),
    (Part::Clipboard, "Clipboard", "What you copied before"),
    (
        Part::Signs,
        "Signs",
        "Sound, network, Bluetooth, battery and notifications",
    ),
    (Part::Day, "Date", ""),
    (Part::Time, "Clock", ""),
];

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    const EDGES: [(&str, Edge); 4] = [
        ("Bottom", Edge::Bottom),
        ("Top", Edge::Top),
        ("Left", Edge::Left),
        ("Right", Edge::Right),
    ];
    const SIZES: [(&str, u32); 4] = [
        ("Slim", 36),
        ("Medium", 48),
        ("Large", 60),
        ("Extra large", 76),
    ];
    const SHOWN: [(&str, Buttons); 2] = [("Icons", Buttons::Icons), ("Names", Buttons::Names)];
    const HOURS: [(&str, Hours); 3] = [
        ("As the language", Hours::Language),
        ("12 hours", Hours::Twelve),
        ("24 hours", Hours::TwentyFour),
    ];

    let is_one_of_several = app.screens.here.len() > 1;
    let is_everywhere = app.settings.panel.is_everywhere;
    let screens = [("The first one".to_owned(), None)]
        .into_iter()
        .chain(
            app.screens
                .here
                .iter()
                .map(|screen| (screen.label(), Some(screen.name().to_owned()))),
        )
        .collect();
    let mut place = vec![
        sheet.choice("Edge of the screen", "", &EDGES, |settings| {
            &mut settings.panel.edge
        }),
        sheet.choice("Size", "How thick the panel is", &SIZES, |settings| {
            &mut settings.panel.thickness
        }),
        sheet.number(
            "Exact size",
            "",
            Reach {
                least: Panel::THINNEST,
                most: Panel::THICKEST,
                step: 2.0,
                unit: "px",
            },
            |settings| &mut settings.panel.thickness,
        ),
    ];

    if is_one_of_several {
        place.push(sheet.switch("On every screen", "", |settings| {
            &mut settings.panel.is_everywhere
        }));
    }

    if is_one_of_several && !is_everywhere {
        place.push(sheet.drops("Screen", "", screens, |settings| &mut settings.panel.screen));
    }

    let is_upright = matches!(app.settings.panel.edge, Edge::Left | Edge::Right);
    let shown_by = (!is_upright).then(|| {
        sheet.choice("Show windows by", "", &SHOWN, |settings| {
            &mut settings.panel.buttons
        })
    });
    let mut windows: Vec<Row> = shown_by.into_iter().collect();

    windows.push(sheet.switch("One button for each program", "", |settings| {
        &mut settings.panel.is_stacked
    }));

    if is_one_of_several && is_everywhere {
        windows.push(
            sheet.switch("Only the windows of its own screen", "", |settings| {
                &mut settings.panel.shows_only_its_windows
            }),
        );
    }

    let clock = vec![sheet.choice("Hours", "", &HOURS, |settings| &mut settings.time.hours)];
    let parts = parts_of(&app.settings.panel.parts);

    sheet.group("Place", place);
    sheet.group("What is on it", parts);
    sheet.group("Windows on it", windows);
    sheet.group("Clock", clock);
}

fn parts_of(shown: &[Part]) -> Vec<Row> {
    let left_out = PARTS
        .iter()
        .map(|(part, ..)| *part)
        .filter(|part| !shown.contains(part));

    shown
        .iter()
        .copied()
        .chain(left_out)
        .map(|part| row_of(part, shown))
        .collect()
}

fn row_of(part: Part, shown: &[Part]) -> Row {
    let (_, name, about) = PARTS
        .into_iter()
        .find(|(known, ..)| *known == part)
        .unwrap_or((part, "", ""));
    let at = shown.iter().position(|known| *known == part);
    let turned = Change::by(move |settings| settings.panel.turn(part));
    let step = |icon, by: isize| {
        let to = at
            .and_then(|at| at.checked_add_signed(by))
            .filter(|to| *to < shown.len());

        Element::icon(
            icon,
            to.zip(at).map(|(to, at)| {
                Change::by(move |settings| {
                    let parts = &mut settings.panel.parts;

                    if at.max(to) < parts.len() {
                        parts.swap(at, to);
                    }
                })
                .into()
            }),
        )
    };

    let switch = Element::setting(
        name,
        about,
        Setting::Switch {
            is_on: at.is_some(),
            turned: turned.into(),
        },
        None,
    );

    Row::of(
        name,
        about,
        Element::row(vec![
            step(Icon::Up, -1).told("Before the one above"),
            step(Icon::Down, 1).told("After the one below"),
            switch,
        ]),
    )
}
