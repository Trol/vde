use vde_config::{Arranged, Opens, Start};

use crate::{
    sheet::{Reach, Sheet},
    words,
};

pub fn fill(sheet: &mut Sheet) {
    let opens = [
        (words::start_opens_menu(), Opens::Menu),
        (words::start_opens_search(), Opens::Search),
    ];
    let arranged = [
        (words::icons(), Arranged::Grid),
        (words::start_arranged_list(), Arranged::List),
    ];

    let length = Reach {
        least: Start::SMALLEST,
        most: Start::LARGEST,
        step: 10.0,
        unit: "px",
    };
    let looks = vec![
        sheet.choice(words::start_super_opens(), "", &opens, |settings| {
            &mut settings.start.opens
        }),
        sheet.choice(words::start_programs_as(), "", &arranged, |settings| {
            &mut settings.start.arranged
        }),
        sheet.switch(
            words::start_kinds_of_programs(),
            words::start_kinds_of_programs_about(),
            |settings| &mut settings.start.shows_kinds,
        ),
        sheet.number(
            words::start_used_most(),
            words::start_used_most_about(),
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
        sheet.number(
            words::width(),
            words::start_size_about(),
            length,
            |settings| &mut settings.start.width,
        ),
        sheet.number(words::height(), "", length, |settings| {
            &mut settings.start.height
        }),
    ];

    sheet.group(words::start_group_menu(), looks);
    sheet.group(words::size(), size);
}
