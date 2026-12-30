use vde_config::{Desks, Switcher, TitleBars};

use crate::sheet::{Reach, Row, Sheet};

pub fn fill(sheet: &mut Sheet) {
    let bars = title_bars(sheet);
    let switcher = sheet.choice(
        "Alt and Tab show",
        "What the windows are chosen by",
        &[
            ("Pictures", Switcher::Pictures),
            ("Icons and names", Switcher::Icons),
        ],
        |settings| &mut settings.windows.switcher,
    );
    let desks = sheet.number(
        "How many",
        "Super, Ctrl and an arrow go from one to the next",
        Reach {
            least: 1,
            most: Desks::MOST,
            step: 1.0,
            unit: "",
        },
        |settings| &mut settings.desks.count,
    );

    sheet.group("Title bars", bars);
    sheet.group("Going from window to window", vec![switcher]);
    sheet.group("Desktops", vec![desks]);
}

pub fn title_bars(sheet: &mut Sheet) -> Vec<Row> {
    const HEIGHTS: [(&str, TitleBars); 3] = [
        ("Slim", TitleBars::Small),
        ("Normal", TitleBars::Usual),
        ("Tall", TitleBars::Large),
    ];

    vec![
        sheet.choice("Title bar height", "", &HEIGHTS, |settings| {
            &mut settings.windows.title_bars
        }),
        sheet.switch(
            "Program icon in the title bar",
            "A click on it opens the menu of the window, two close it",
            |settings| &mut settings.windows.shows_icons,
        ),
    ]
}
