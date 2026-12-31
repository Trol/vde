use vde_config::{Allowed, Bar, OnDesktop, OpensAs, OpensAt, Ruled};

use super::Thing;
use crate::{pages::screens::Known, words};

pub fn sentence(ruled: &Ruled, screens: &[Known]) -> String {
    let mut phrases: Vec<String> = Vec::new();

    for thing in Thing::ALL {
        let first = if phrases.is_empty() { "yes" } else { "no" };

        phrases.extend(phrase(thing, ruled, first, screens));
    }

    phrases.join(" · ")
}

pub fn screen_of(stored: &str, screens: &[Known]) -> String {
    match screens.iter().find(|screen| screen.name() == stored) {
        Some(screen) => screen.label(),
        None if screens.is_empty() => stored.to_owned(),
        None => words::rules_screen_away(stored),
    }
}

pub fn opens_as(shape: OpensAs) -> &'static str {
    match shape {
        OpensAs::Normal => words::rules_opens_normal(),
        OpensAs::Maximized => words::rules_opens_maximized(),
        OpensAs::FullScreen => words::rules_opens_full_screen(),
        OpensAs::Minimized => words::rules_opens_minimized(),
        OpensAs::LeftHalf => words::rules_opens_left_half(),
        OpensAs::RightHalf => words::rules_opens_right_half(),
        OpensAs::TopLeft => words::rules_opens_upper_left(),
        OpensAs::TopRight => words::rules_opens_upper_right(),
        OpensAs::BottomLeft => words::rules_opens_lower_left(),
        OpensAs::BottomRight => words::rules_opens_lower_right(),
    }
}

pub fn place(at: OpensAt) -> &'static str {
    match at {
        OpensAt::TheMiddle => words::rules_place_middle(),
        OpensAt::ThePointer => words::rules_place_pointer(),
        OpensAt::WhereItWas => words::rules_place_last(),
        OpensAt::Place { .. } => words::rules_place_at(),
    }
}

fn phrase(thing: Thing, ruled: &Ruled, first: &str, screens: &[Known]) -> Option<String> {
    let either = |is_so: Option<bool>, yes: fn() -> &'static str, no: fn() -> &'static str| {
        is_so.map(|is_so| if is_so { yes() } else { no() }.to_owned())
    };
    let allowed =
        |allowed: Option<Allowed>, always: fn() -> &'static str, never: fn() -> &'static str| {
            either(
                allowed.map(|allowed| allowed == Allowed::Always),
                always,
                never,
            )
        };

    match thing {
        Thing::OnTop => either(
            ruled.stays_on_top,
            words::rules_says_on_top,
            words::rules_says_not_on_top,
        ),

        Thing::Desktop => ruled.desktop.map(|desktop| match desktop {
            OnDesktop::All => words::rules_says_all_desktops().to_owned(),
            OnDesktop::One(number) => words::rules_says_desktop(first, number),
        }),

        Thing::Screen => ruled
            .screen
            .as_deref()
            .map(|screen| words::rules_says_screen(first, screen_of(screen, screens))),

        Thing::OpensAs => ruled.opens_as.map(|shape| match shape {
            OpensAs::Normal => words::rules_says_normal(first),
            OpensAs::Maximized => words::rules_says_maximized(first),
            OpensAs::FullScreen => words::rules_says_full_screen(first),
            OpensAs::Minimized => words::rules_says_minimized(first),
            OpensAs::LeftHalf => words::rules_says_left_half().to_owned(),
            OpensAs::RightHalf => words::rules_says_right_half().to_owned(),
            OpensAs::TopLeft => words::rules_says_upper_left().to_owned(),
            OpensAs::TopRight => words::rules_says_upper_right().to_owned(),
            OpensAs::BottomLeft => words::rules_says_lower_left().to_owned(),
            OpensAs::BottomRight => words::rules_says_lower_right().to_owned(),
        }),

        Thing::Place => ruled.opens_at.map(|at| match at {
            OpensAt::TheMiddle => words::rules_says_middle(first),
            OpensAt::ThePointer => words::rules_says_pointer(first),
            OpensAt::WhereItWas => words::rules_says_last(first),
            OpensAt::Place { x, y } => words::rules_says_at(x, y),
        }),

        Thing::Size => ruled
            .size
            .map(|size| words::rules_says_size(size.height, size.width)),

        Thing::Keyboard => either(
            ruled.takes_the_keyboard,
            words::rules_says_takes_keyboard,
            words::rules_says_background,
        ),

        Thing::Taskbar => either(
            ruled.in_the_taskbar,
            words::rules_says_taskbar,
            words::rules_says_no_taskbar,
        ),

        Thing::Switcher => either(
            ruled.in_the_switcher,
            words::rules_says_switcher,
            words::rules_says_no_switcher,
        ),

        Thing::TitleBar => either(
            ruled.title_bar.map(|bar| bar == Bar::Always),
            words::rules_says_vde_title_bar,
            words::rules_says_no_title_bar,
        ),

        Thing::SeeThrough => ruled.opacity.map(words::rules_says_see_through),
        Thing::Unused => ruled
            .opacity_unused
            .map(words::rules_says_see_through_unused),

        Thing::Animations => either(
            ruled.animated,
            words::rules_says_animations,
            words::rules_says_no_animations,
        ),

        Thing::Front => either(
            ruled.comes_forward,
            words::rules_says_front,
            words::rules_says_never_front,
        ),

        Thing::AllKeys => either(
            ruled.gets_all_keys,
            words::rules_says_all_keys,
            words::rules_says_not_all_keys,
        ),

        Thing::Awake => either(
            ruled.keeps_awake,
            words::rules_says_awake,
            words::rules_says_sleeps,
        ),

        Thing::Black => either(
            ruled.hidden_from_captures,
            words::rules_says_black,
            words::rules_says_seen,
        ),

        Thing::Refresh => allowed(
            ruled.variable_refresh,
            words::rules_says_refresh_always,
            words::rules_says_refresh_never,
        ),

        Thing::Tearing => allowed(
            ruled.tearing,
            words::rules_says_tearing,
            words::rules_says_no_tearing,
        ),
    }
}
