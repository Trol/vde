use crate::{
    node::Urgency,
    tree::{WINDOW_ITSELF, urgency_number},
};

pub const ROOT: &str = "/org/a11y/atspi/accessible/root";

const OBJECTS: &str = "/org/a11y/atspi/accessible";
const OBJECT_EVENTS: &str = "org.a11y.atspi.Event.Object";
const WINDOW_EVENTS: &str = "org.a11y.atspi.Event.Window";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Program,
    Node(u32, u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Object(&'static str),
    Window(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Any {
    Nothing,
    Text(String),
    Number(f64),
    Object(Target),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub at: Target,
    pub kind: Kind,
    pub detail: String,
    pub first: i32,
    pub second: i32,
    pub any: Any,
}

impl Target {
    pub fn path(self) -> String {
        match self {
            Self::Program => ROOT.to_owned(),
            Self::Node(window, node) => format!("{OBJECTS}/{window}/{node}"),
        }
    }

    pub fn of(path: &str) -> Option<Self> {
        if path == ROOT {
            return Some(Self::Program);
        }

        let (window, node) = path
            .strip_prefix(OBJECTS)?
            .strip_prefix('/')?
            .split_once('/')?;

        Some(Self::Node(window.parse().ok()?, node.parse().ok()?))
    }
}

impl Kind {
    pub const fn interface(self) -> &'static str {
        match self {
            Self::Object(_) => OBJECT_EVENTS,
            Self::Window(_) => WINDOW_EVENTS,
        }
    }

    pub const fn member(self) -> &'static str {
        match self {
            Self::Object(member) | Self::Window(member) => member,
        }
    }
}

impl Event {
    pub fn object(
        at: Target,
        member: &'static str,
        detail: &str,
        (first, second): (i32, i32),
        any: Any,
    ) -> Self {
        Self {
            at,
            kind: Kind::Object(member),
            detail: detail.to_owned(),
            first,
            second,
            any,
        }
    }

    pub fn announcement(window: u32, words: String, urgency: Urgency) -> Self {
        Self::object(
            Target::Node(window, WINDOW_ITSELF),
            "Announcement",
            "",
            (urgency_number(urgency), 0),
            Any::Text(words),
        )
    }
}
