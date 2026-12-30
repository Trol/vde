mod app;
mod desk;
mod desktop;
mod element;
mod error;
mod extent;
mod face;
mod page;
mod raised;
mod sheets;
mod stage;
mod starting;
mod touch;
mod window;

pub use vde_config as config;
pub use vde_render as render;
pub use vde_theme as theme;
pub use vde_wayland as wayland;
pub use vde_widgets as widgets;

pub use crate::{
    app::{App, Asking, Command, Place, Ready, TabAsked, run, run_on_every_screen},
    desk::{Desk, Post},
    element::{
        Button, Cell, Drawn, Element, Item, Leaf, Many, Menus, Pen, Setting, Sign, Text, Tile,
        Tone, Turned, Typing, Way,
    },
    error::{Error, Result},
    extent::Extent,
    starting::said_to_a_new_program,
};
