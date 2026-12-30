use std::rc::Rc;

use vde_programs::Entry as Program;
use vde_toolkit::{
    Menus,
    config::{Bindings, Does, Panel, Part},
    wayland::{OpenWindow, screens_here},
    widgets::{Entry, Icon},
};

use crate::{Message, stacks::Stack, title_of};

type Menu = Vec<Vec<Entry<Message>>>;

pub const fn entry(icon: Icon, text: String, means: Message) -> Entry<Message> {
    Entry {
        means,
        icon,
        text,
        about: String::new(),
        chords: Vec::new(),
        marked: None,
    }
}

pub fn menu_of_the_panel(panel: &Panel) -> Menu {
    const SIZES: [(&str, u32); 4] = [
        ("Size: slim", 36),
        ("Size: medium", 48),
        ("Size: large", 60),
        ("Size: extra large", 76),
    ];

    let ticked = |is_so| if is_so { Icon::Check } else { Icon::Blank };
    let sizes = SIZES
        .into_iter()
        .map(|(name, thickness)| {
            entry(
                ticked(panel.thick() == thickness),
                name.to_owned(),
                Message::MakeThick(thickness),
            )
        })
        .collect();
    let parts = [
        (Part::Desks, "Desktops"),
        (Part::Windows, "Windows and pinned programs"),
        (Part::Signs, "Signs"),
        (Part::Day, "Date"),
        (Part::Time, "Clock"),
    ]
    .into_iter()
    .map(|(part, name)| {
        entry(
            ticked(panel.parts.contains(&part)),
            name.to_owned(),
            Message::Turn(part),
        )
    })
    .collect();
    let more = vec![entry(
        Icon::Settings,
        "Panel settings".to_owned(),
        Message::OpenTheSettings("Panel"),
    )];

    [parts, sizes, more].into()
}

pub fn menu_of_a_window(window: &OpenWindow, desks: u32, keys: &Bindings) -> Menu {
    let with_a_key = |does, entry: Entry<Message>| Entry {
        chords: keys.of(does).iter().map(ToString::to_string).collect(),
        ..entry
    };
    let fill = if window.is_filling {
        "As it was before it filled the screen"
    } else {
        "Fill the screen"
    };
    let sizes = vec![
        with_a_key(
            Does::Minimize,
            entry(
                Icon::Minimize,
                "Minimize".to_owned(),
                Message::Minimize(window.clone()),
            ),
        ),
        with_a_key(Does::Maximize, maximize(window)),
        with_a_key(
            Does::FillTheScreen,
            entry(Icon::Fill, fill.to_owned(), Message::Fill(window.clone())),
        ),
    ];
    let on_top = if window.stays_on_top {
        (Icon::Check, "Stays on top")
    } else {
        (Icon::Pin, "Stay on top")
    };
    let does = vec![
        with_a_key(
            Does::StayOnTop,
            entry(
                on_top.0,
                on_top.1.to_owned(),
                Message::StayOnTop(window.clone()),
            ),
        ),
        entry(
            Icon::Camera,
            "Take a picture of it".to_owned(),
            Message::TakeAPicture(window.clone()),
        ),
    ];
    let places = [
        ("Place it", tiles(window)),
        ("To another screen", screens(window)),
        (
            "To another desktop",
            desktops(std::slice::from_ref(window), desks),
        ),
    ]
    .into_iter()
    .filter(|(_, places)| !places.is_empty())
    .map(|(text, places)| entry(Icon::Right, text.to_owned(), Message::Offer(vec![places])))
    .collect();
    let close = vec![with_a_key(
        Does::Close,
        entry(
            Icon::Close,
            if window.is_hung { "End it" } else { "Close" }.to_owned(),
            Message::Close(vec![window.clone()]),
        ),
    )];

    [sizes, does, places, close].into()
}

fn more(window: &OpenWindow) -> Entry<Message> {
    entry(
        Icon::Right,
        "More".to_owned(),
        Message::More(window.clone()),
    )
}

fn maximize(window: &OpenWindow) -> Entry<Message> {
    let (icon, text) = if window.is_maximized {
        (Icon::Restore, "As it was")
    } else {
        (Icon::Maximize, "Maximize")
    };

    entry(icon, text.to_owned(), Message::Maximize(window.clone()))
}

fn tiles(window: &OpenWindow) -> Vec<Entry<Message>> {
    [
        ("To the left half", "left"),
        ("To the right half", "right"),
        ("To the upper half", "top"),
        ("To the lower half", "bottom"),
        ("To the upper left", "top-left"),
        ("To the upper right", "top-right"),
        ("To the lower left", "bottom-left"),
        ("To the lower right", "bottom-right"),
    ]
    .into_iter()
    .map(|(text, tile)| {
        entry(
            Icon::Window,
            text.to_owned(),
            Message::Put(window.clone(), tile),
        )
    })
    .collect()
}

fn screens(window: &OpenWindow) -> Vec<Entry<Message>> {
    screens_here()
        .unwrap_or_default()
        .into_iter()
        .filter(|screen| screen.name != window.screen)
        .map(|screen| {
            entry(
                Icon::Window,
                format!("To {}", screen.name),
                Message::MoveTo(window.clone(), screen.name),
            )
        })
        .collect()
}

fn desktops(windows: &[OpenWindow], desks: u32) -> Vec<Entry<Message>> {
    let on = windows.first().and_then(|window| window.desk);

    (1..=desks)
        .filter(|desk| Some(*desk) != on)
        .map(|desk| (format!("To desktop {desk}"), Some(desk)))
        .chain(on.map(|_| ("To all desktops".to_owned(), None)))
        .filter(|_| desks > 1 && !windows.is_empty())
        .map(|(text, desk)| entry(Icon::Arrow, text, Message::Send(windows.to_vec(), desk)))
        .collect()
}

pub fn menu_of(stack: Stack<OpenWindow>, program: Option<Program>, desks: u32) -> Menus<Message> {
    Rc::new(move || {
        let windows = stack
            .windows
            .iter()
            .map(|window| {
                let (icon, text) = match stack.windows.as_slice() {
                    [_] if window.is_active => (Icon::Minimize, "Minimize".to_owned()),
                    [_] => (Icon::Window, "Bring to the front".to_owned()),
                    _ => (Icon::Window, title_of(window).to_owned()),
                };

                entry(icon, text, Message::Pressed(window.clone()))
            })
            .chain(match stack.windows.as_slice() {
                [window] => vec![maximize(window), more(window)],
                _ => Vec::new(),
            })
            .collect();
        let start = program.iter().map(|program| {
            let text = if stack.windows.is_empty() {
                "Open"
            } else {
                "Open another"
            };

            entry(
                Icon::Plus,
                text.to_owned(),
                Message::Begin(Box::new(program.clone())),
            )
        });
        let pin = (stack.is_pinned || program.is_some()).then(|| {
            let text = if stack.is_pinned {
                "Take off the panel"
            } else {
                "Keep on the panel"
            };

            entry(
                Icon::Pin,
                text.to_owned(),
                Message::Pin(stack.program.clone(), !stack.is_pinned),
            )
        });
        let close = (!stack.windows.is_empty()).then(|| {
            let text = match stack.windows.as_slice() {
                [window] if window.is_hung => "End it",
                [_] => "Close",
                _ => "Close all",
            };

            entry(
                Icon::Close,
                text.to_owned(),
                Message::Close(stack.windows.clone()),
            )
        });

        [
            windows,
            start.chain(pin).collect(),
            if stack.windows.len() > 1 {
                desktops(&stack.windows, desks)
            } else {
                Vec::new()
            },
            close.into_iter().collect(),
        ]
        .into_iter()
        .filter(|group: &Vec<Entry<Message>>| !group.is_empty())
        .collect()
    })
}
