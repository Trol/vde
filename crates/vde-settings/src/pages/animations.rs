use vde_config::{Comes, Crosses, Motion, Settings};

use crate::sheet::{Lens, Reach, Row, Sheet};

pub fn fill(sheet: &mut Sheet) {
    const SPEEDS: [(&str, f64); 4] = [
        ("Slow", 0.5),
        ("Normal", 1.0),
        ("Fast", 1.6),
        ("Very fast", 2.5),
    ];
    const COMES: [(&str, Comes); 4] = [
        ("Grow", Comes::Growing),
        ("Rise", Comes::Rising),
        ("Fade", Comes::Fading),
        ("None", Comes::AtOnce),
    ];
    const CROSSES: [(&str, Crosses); 3] = [
        ("Slide", Crosses::Sliding),
        ("Fade", Crosses::Fading),
        ("None", Crosses::AtOnce),
    ];

    let is_on = sheet.now(|settings: &mut Settings| &mut settings.motion.is_on);
    let switch = sheet.switch("Animations", "", |settings| &mut settings.motion.is_on);

    if !is_on {
        sheet.group("", vec![switch]);
        return;
    }

    let whole = vec![
        switch,
        sheet.choice("Speed", "", &SPEEDS, |settings| &mut settings.motion.speed),
        sheet.share(
            "Exact speed",
            "Of all of them together",
            Reach {
                least: Motion::SLOWEST,
                most: Motion::FASTEST,
                step: 0.05,
                unit: "%",
            },
            |settings| &mut settings.motion.speed,
        ),
    ];
    let windows = vec![
        sheet.choice(
            "Opening and closing",
            "Minimized ones go into the panel and come out of it",
            &COMES,
            |settings| &mut settings.motion.windows,
        ),
        lasting(sheet, |settings| &mut settings.motion.windows_last),
        sheet.switch(
            "Glide to a new size",
            "When maximized, put to a side or filling the screen",
            |settings| &mut settings.motion.sizes_move,
        ),
        lasting(sheet, |settings| &mut settings.motion.sizes_last),
    ];
    let desktops = vec![
        sheet.choice("Going to another", "", &CROSSES, |settings| {
            &mut settings.motion.desktops
        }),
        lasting(sheet, |settings| &mut settings.motion.desktops_last),
    ];
    let menus = vec![
        sheet.choice("Opening and closing", "", &COMES, |settings| {
            &mut settings.motion.menus
        }),
        lasting(sheet, |settings| &mut settings.motion.menus_last),
    ];
    let notices = vec![
        sheet.choice("Coming and going", "", &CROSSES, |settings| {
            &mut settings.motion.notices
        }),
        lasting(sheet, |settings| &mut settings.motion.notices_last),
    ];

    sheet.group("", whole);
    sheet.group("Windows", windows);
    sheet.group("Desktops", desktops);
    sheet.group("Menus and search", menus);
    sheet.group("Notifications and the panel", notices);
}

fn lasting(sheet: &mut Sheet, lens: impl Lens<u32>) -> Row {
    const SHORTEST: u32 = 40;

    sheet.number(
        "How long",
        "",
        Reach {
            least: SHORTEST,
            most: Motion::LONGEST,
            step: 10.0,
            unit: "ms",
        },
        lens,
    )
}
