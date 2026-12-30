use vde_config::{Buttons, Hiding, Hours, Panel, Part};
use vde_core::Edge;
use vde_toolkit::{Element, Setting, widgets::Icon};

use crate::{
    SettingsApp,
    sheet::{Change, Reach, Row, Sheet},
    words,
};

type Said = fn() -> &'static str;

const PARTS: [(Part, Said, Said); 8] = [
    (Part::Start, words::panel_part_start, || ""),
    (
        Part::Desks,
        words::group_desktops,
        words::panel_part_desks_about,
    ),
    (
        Part::Windows,
        words::group_windows,
        words::panel_part_windows_about,
    ),
    (
        Part::Space,
        words::panel_part_space,
        words::panel_part_space_about,
    ),
    (
        Part::Clipboard,
        words::clipboard,
        words::panel_part_clipboard_about,
    ),
    (
        Part::Signs,
        words::panel_part_signs,
        words::panel_part_signs_about,
    ),
    (Part::Day, words::panel_part_day, || ""),
    (Part::Time, words::panel_part_time, || ""),
];

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    let edges = [
        (words::edge_bottom(), Edge::Bottom),
        (words::edge_top(), Edge::Top),
        (words::edge_left(), Edge::Left),
        (words::edge_right(), Edge::Right),
    ];
    let sizes = [
        (words::size_slim(), 36),
        (words::size_medium(), 48),
        (words::size_large(), 60),
        (words::size_extra_large(), 76),
    ];
    let shown = [
        (words::icons(), Buttons::Icons),
        (words::panel_names(), Buttons::Names),
    ];
    let hours = [
        (words::panel_hours_language(), Hours::Language),
        (words::panel_hours_twelve(), Hours::Twelve),
        (words::panel_hours_twenty_four(), Hours::TwentyFour),
    ];

    let hidings = [
        (words::panel_hides_never(), Hiding::Never),
        (words::panel_hides_when_touched(), Hiding::WhenTouched),
        (words::panel_hides_always(), Hiding::Always),
    ];

    let is_one_of_several = app.screens.here.len() > 1;
    let is_everywhere = app.settings.panel.is_everywhere;
    let screens = [(words::panel_first_screen().to_owned(), None)]
        .into_iter()
        .chain(
            app.screens
                .here
                .iter()
                .map(|screen| (screen.label(), Some(screen.name().to_owned()))),
        )
        .collect();
    let mut place = vec![
        sheet.choice(words::panel_edge(), "", &edges, |settings| {
            &mut settings.panel.edge
        }),
        sheet.choice(
            words::size(),
            words::panel_size_about(),
            &sizes,
            |settings| &mut settings.panel.thickness,
        ),
        sheet.number(
            words::panel_exact_size(),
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

    place.push(sheet.switch(
        words::panel_floats(),
        words::panel_floats_about(),
        |settings| &mut settings.panel.floats,
    ));

    if app.settings.panel.floats {
        place.push(sheet.switch(
            words::panel_makes_way(),
            words::panel_makes_way_about(),
            |settings| &mut settings.panel.makes_way,
        ));
    }

    place.push(sheet.choice(
        words::panel_hides(),
        words::panel_hides_about(),
        &hidings,
        |settings| &mut settings.panel.hides,
    ));

    if is_one_of_several {
        place.push(sheet.switch(words::panel_every_screen(), "", |settings| {
            &mut settings.panel.is_everywhere
        }));
    }

    if is_one_of_several && !is_everywhere {
        place.push(sheet.drops(words::screen(), "", screens, |settings| {
            &mut settings.panel.screen
        }));
    }

    let is_upright = matches!(app.settings.panel.edge, Edge::Left | Edge::Right);
    let shown_by = (!is_upright).then(|| {
        sheet.choice(words::panel_show_windows_by(), "", &shown, |settings| {
            &mut settings.panel.buttons
        })
    });
    let mut windows: Vec<Row> = shown_by.into_iter().collect();

    windows.push(sheet.switch(words::panel_one_button(), "", |settings| {
        &mut settings.panel.is_stacked
    }));

    if is_one_of_several && is_everywhere {
        windows.push(
            sheet.switch(words::panel_only_own_windows(), "", |settings| {
                &mut settings.panel.shows_only_its_windows
            }),
        );
    }

    let clock = vec![sheet.choice(words::panel_hours(), "", &hours, |settings| {
        &mut settings.time.hours
    })];
    let parts = parts_of(&app.settings.panel.parts);

    sheet.group(words::place(), place);
    sheet.group(words::panel_what_is_on_it(), parts);
    sheet.group(words::panel_windows_on_it(), windows);
    sheet.group(words::panel_part_time(), clock);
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
    let (name, about) = PARTS
        .into_iter()
        .find(|(known, ..)| *known == part)
        .map_or(("", ""), |(_, name, about)| (name(), about()));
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
            step(Icon::Up, -1).told(words::before_the_one_above()),
            step(Icon::Down, 1).told(words::after_the_one_below()),
            switch,
        ]),
    )
}
