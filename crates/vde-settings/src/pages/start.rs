use vde_config::{Arranged, Opens, Start};

use crate::sheet::{Reach, Sheet};

pub fn fill(sheet: &mut Sheet) {
    const OPENS: [(&str, Opens); 2] = [
        ("The menu", Opens::Menu),
        ("Only the search", Opens::Search),
    ];
    const ARRANGED: [(&str, Arranged); 2] = [("Icons", Arranged::Grid), ("A list", Arranged::List)];

    let length = Reach {
        least: Start::SMALLEST,
        most: Start::LARGEST,
        step: 10.0,
        unit: "px",
    };
    let looks = vec![
        sheet.choice("Super key opens", "", &OPENS, |settings| {
            &mut settings.start.opens
        }),
        sheet.choice("Programs as", "", &ARRANGED, |settings| {
            &mut settings.start.arranged
        }),
        sheet.switch(
            "Kinds of programs",
            "Internet, games and the others beside the programs",
            |settings| &mut settings.start.shows_kinds,
        ),
        sheet.number(
            "Used most",
            "How many of those you use most are shown first",
            Reach {
                least: 0,
                most: 24,
                step: 1.0,
                unit: "",
            },
            |settings| &mut settings.start.most_used,
        ),
    ];
    let size = vec![
        sheet.number("Width", "", length, |settings| &mut settings.start.width),
        sheet.number("Height", "", length, |settings| &mut settings.start.height),
    ];

    sheet.group("Menu", looks);
    sheet.group("Size", size);
}
