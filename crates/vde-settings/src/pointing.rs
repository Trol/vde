use vde_config::{Clicks, Pace, Pointer, Settings, Touchpad};
use vde_toolkit::widgets::{Control, Field, Number, Said};

use crate::{choice, named};

pub const SECTION: usize = 6;
pub const GROUPS: [&str; 2] = ["Mouse", "Touchpad"];

const SPEED: &str = "pointer.speed";
const PACE: &str = "pointer.pace";
const SCROLL_SPEED: &str = "pointer.scroll-speed";
const NATURAL: &str = "pointer.natural-scrolling";
const LEFT_HANDED: &str = "pointer.left-handed";
const PAD_ON: &str = "touchpad.on";
const PAD_SPEED: &str = "touchpad.speed";
const PAD_PACE: &str = "touchpad.pace";
const PAD_SCROLL_SPEED: &str = "touchpad.scroll-speed";
const PAD_NATURAL: &str = "touchpad.natural-scrolling";
const TAPS: &str = "touchpad.taps";
const DRAGS: &str = "touchpad.drags-after-a-tap";
const CLICKS: &str = "touchpad.clicks";
const RESTS: &str = "touchpad.rests-while-typing";
const PACES: [(&str, Pace); 2] = [
    ("As far as the hand", Pace::Even),
    ("Farther when fast", Pace::Grows),
];
const CLICKED: [(&str, Clicks); 2] = [
    ("By fingers", Clicks::ByFingers),
    ("By place", Clicks::ByPlace),
];

pub fn is_changed(settings: &mut Settings, key: &str, said: &Said) -> bool {
    let usual = Settings::default();
    let text = match said {
        Said::Text(text) => text.trim(),
        _ => "",
    };
    let fraction = |unless_said: f64| match said {
        Said::Fraction(fraction) => *fraction,
        _ => unless_said,
    };
    let yes = |unless_said: bool| match said {
        Said::Yes(yes) => *yes,
        _ => unless_said,
    };
    let Settings {
        pointer, touchpad, ..
    } = settings;

    match key {
        SPEED => pointer.speed = fraction(usual.pointer.speed),
        PACE => pointer.pace = named(&PACES, text).unwrap_or(usual.pointer.pace),
        SCROLL_SPEED => pointer.scroll_speed = fraction(usual.pointer.scroll_speed),
        NATURAL => pointer.scrolls_naturally = yes(usual.pointer.scrolls_naturally),
        LEFT_HANDED => pointer.is_left_handed = yes(usual.pointer.is_left_handed),
        PAD_ON => touchpad.is_on = yes(usual.touchpad.is_on),
        PAD_SPEED => touchpad.speed = fraction(usual.touchpad.speed),
        PAD_PACE => touchpad.pace = named(&PACES, text).unwrap_or(usual.touchpad.pace),
        PAD_SCROLL_SPEED => touchpad.scroll_speed = fraction(usual.touchpad.scroll_speed),
        PAD_NATURAL => touchpad.scrolls_naturally = yes(usual.touchpad.scrolls_naturally),
        TAPS => touchpad.taps = yes(usual.touchpad.taps),
        DRAGS => touchpad.drags_after_a_tap = yes(usual.touchpad.drags_after_a_tap),
        CLICKS => touchpad.clicks = named(&CLICKED, text).unwrap_or(usual.touchpad.clicks),
        RESTS => touchpad.rests_while_typing = yes(usual.touchpad.rests_while_typing),
        _ => return false,
    }

    true
}

pub fn fields(settings: &Settings) -> Vec<Field> {
    of_the_mouse(&settings.pointer)
        .into_iter()
        .chain(of_the_touchpad(&settings.touchpad))
        .map(|field| Field {
            section: SECTION,
            ..field
        })
        .collect()
}

fn of_the_mouse(pointer: &Pointer) -> Vec<Field> {
    let usual = Pointer::default();

    [
        Field::new(
            SPEED,
            "Speed",
            "How far the pointer goes",
            speed(pointer.speed),
            &speed(usual.speed),
        ),
        Field::new(
            PACE,
            "Goes",
            "Farther the faster you are, or not",
            choice(&PACES, pointer.pace),
            &choice(&PACES, usual.pace),
        ),
        Field::new(
            SCROLL_SPEED,
            "Speed of the wheel",
            "How far one turn of it goes",
            scroll_speed(pointer.scroll_speed),
            &scroll_speed(usual.scroll_speed),
        ),
        Field::new(
            NATURAL,
            "The page follows the wheel",
            "What is read moves along with the finger, not against it",
            Control::switch(pointer.scrolls_naturally),
            &Control::switch(usual.scrolls_naturally),
        ),
        Field::new(
            LEFT_HANDED,
            "For the left hand",
            "The left and the right button change places",
            Control::switch(pointer.is_left_handed),
            &Control::switch(usual.is_left_handed),
        ),
    ]
    .into_iter()
    .map(|field| Field {
        group: "Mouse",
        ..field
    })
    .collect()
}

fn of_the_touchpad(touchpad: &Touchpad) -> Vec<Field> {
    let usual = Touchpad::default();

    [
        Field::new(
            PAD_ON,
            "In use",
            "Without it only a mouse or a touchscreen points",
            Control::switch(touchpad.is_on),
            &Control::switch(usual.is_on),
        ),
        Field::new(
            PAD_SPEED,
            "Speed",
            "How far the pointer goes",
            speed(touchpad.speed),
            &speed(usual.speed),
        ),
        Field::new(
            PAD_PACE,
            "Goes",
            "Farther the faster you are, or not",
            choice(&PACES, touchpad.pace),
            &choice(&PACES, usual.pace),
        ),
        Field::new(
            TAPS,
            "A tap clicks",
            "One finger clicks, two click with the right button and three with the middle one",
            Control::switch(touchpad.taps),
            &Control::switch(usual.taps),
        ),
        Field::new(
            DRAGS,
            "A tap and a touch drag",
            "Touched again right after a tap, what is below the pointer is held",
            Control::switch(touchpad.drags_after_a_tap),
            &Control::switch(usual.drags_after_a_tap),
        ),
        Field::new(
            CLICKS,
            "Pressed down",
            "Two fingers are the right button, or the right corner is",
            choice(&CLICKED, touchpad.clicks),
            &choice(&CLICKED, usual.clicks),
        ),
        Field::new(
            PAD_NATURAL,
            "The page follows the fingers",
            "What is read moves along with them, not against them",
            Control::switch(touchpad.scrolls_naturally),
            &Control::switch(usual.scrolls_naturally),
        ),
        Field::new(
            PAD_SCROLL_SPEED,
            "Speed of scrolling",
            "How far two fingers scroll",
            scroll_speed(touchpad.scroll_speed),
            &scroll_speed(usual.scroll_speed),
        ),
        Field::new(
            RESTS,
            "Rests while you type",
            "A hand that lies on it then moves nothing",
            Control::switch(touchpad.rests_while_typing),
            &Control::switch(usual.rests_while_typing),
        ),
    ]
    .into_iter()
    .map(|field| Field {
        group: "Touchpad",
        ..field
    })
    .collect()
}

const fn speed(value: f64) -> Control {
    Control::Number(Number {
        value,
        least: -1.0,
        most: 1.0,
        step: 0.05,
        unit: "%",
        is_whole: false,
        is_slid: true,
        is_said_at_the_end: false,
    })
}

const fn scroll_speed(value: f64) -> Control {
    Control::Number(Number {
        value,
        least: 0.25,
        most: 4.0,
        step: 0.05,
        unit: "%",
        is_whole: false,
        is_slid: true,
        is_said_at_the_end: false,
    })
}
