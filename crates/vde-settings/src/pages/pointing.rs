use vde_config::{Clicks, Pace, Settings};

use crate::sheet::{Reach, Row, Sheet};

const PACES: [(&str, Pace); 2] = [("Steady", Pace::Even), ("Faster when fast", Pace::Grows)];
const SPEED: Reach<f64> = Reach {
    least: -1.0,
    most: 1.0,
    step: 0.05,
    unit: "%",
};
const SCROLLING: Reach<f64> = Reach {
    least: 0.25,
    most: 4.0,
    step: 0.05,
    unit: "%",
};

pub fn fill(sheet: &mut Sheet) {
    let mouse = of_the_mouse(sheet);
    let touchpad = of_the_touchpad(sheet);

    sheet.group("Mouse", mouse);
    sheet.group("Touchpad", touchpad);
}

fn of_the_mouse(sheet: &mut Sheet) -> Vec<Row> {
    vec![
        sheet.share("Pointer speed", "", SPEED, |settings: &mut Settings| {
            &mut settings.pointer.speed
        }),
        sheet.choice(
            "Acceleration",
            "Whether a quick hand takes the pointer farther",
            &PACES,
            |settings| &mut settings.pointer.pace,
        ),
        sheet.share("Scrolling speed", "", SCROLLING, |settings| {
            &mut settings.pointer.scroll_speed
        }),
        sheet.switch(
            "Natural scrolling",
            "The page moves along with the wheel",
            |settings| &mut settings.pointer.scrolls_naturally,
        ),
        sheet.switch(
            "Left-handed",
            "The left and the right button change places",
            |settings| &mut settings.pointer.is_left_handed,
        ),
    ]
}

fn of_the_touchpad(sheet: &mut Sheet) -> Vec<Row> {
    const CLICKS: [(&str, Clicks); 2] = [
        ("Two fingers", Clicks::ByFingers),
        ("The right corner", Clicks::ByPlace),
    ];

    vec![
        sheet.switch("Use the touchpad", "", |settings| {
            &mut settings.touchpad.is_on
        }),
        sheet.share("Pointer speed", "", SPEED, |settings| {
            &mut settings.touchpad.speed
        }),
        sheet.choice(
            "Acceleration",
            "Whether a quick hand takes the pointer farther",
            &PACES,
            |settings| &mut settings.touchpad.pace,
        ),
        sheet.switch(
            "Tap to click",
            "Two fingers click right, three click the middle",
            |settings| &mut settings.touchpad.taps,
        ),
        sheet.switch(
            "Tap and drag",
            "A touch right after a tap holds what is below the pointer",
            |settings| &mut settings.touchpad.drags_after_a_tap,
        ),
        sheet.choice("Right click with", "", &CLICKS, |settings| {
            &mut settings.touchpad.clicks
        }),
        sheet.share("Scrolling speed", "", SCROLLING, |settings| {
            &mut settings.touchpad.scroll_speed
        }),
        sheet.switch(
            "Natural scrolling",
            "The page moves along with the fingers",
            |settings| &mut settings.touchpad.scrolls_naturally,
        ),
        sheet.switch("Rest while typing", "", |settings| {
            &mut settings.touchpad.rests_while_typing
        }),
    ]
}
