use vde_config::Corner;

use crate::sheet::{Reach, Sheet};

pub fn fill(sheet: &mut Sheet) {
    const CORNERS: [(&str, Corner); 6] = [
        ("Top left", Corner::TopLeft),
        ("Top", Corner::Top),
        ("Top right", Corner::TopRight),
        ("Bottom left", Corner::BottomLeft),
        ("Bottom", Corner::Bottom),
        ("Bottom right", Corner::BottomRight),
    ];

    let corners = CORNERS
        .into_iter()
        .map(|(name, corner)| (name.to_owned(), corner))
        .collect();
    let rows = vec![
        sheet.switch(
            "Do not disturb",
            "Only urgent ones are shown, the others wait in the panel",
            |settings| &mut settings.notifications.is_quiet,
        ),
        sheet.drops("Place", "", corners, |settings| {
            &mut settings.notifications.corner
        }),
        sheet.number(
            "At once",
            "How many are shown before the others wait",
            Reach {
                least: 1,
                most: 20,
                step: 1.0,
                unit: "",
            },
            |settings| &mut settings.notifications.at_most,
        ),
        sheet.number(
            "Stay for",
            "Unless the program says how long",
            Reach {
                least: 0,
                most: 60,
                step: 1.0,
                unit: "s",
            },
            |settings| &mut settings.notifications.seconds,
        ),
    ];

    sheet.group("", rows);
}
