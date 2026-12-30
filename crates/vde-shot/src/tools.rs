use std::{rc::Rc, thread};

use vde_core::Rgb;
use vde_toolkit::{
    Button, Element, Setting, Typing,
    config::{Marking, Pictures, Settings, Stroked},
    theme::{Accent, Appearance},
    widgets::Icon,
};

use crate::{
    drawing::{Drawing, Writing},
    marks::{Brush, Tool},
};

pub fn all_of(pictures: &Pictures) -> Vec<Tool> {
    pictures.tools().into_iter().map(Tool::from).collect()
}

pub fn button<M>(tool: Tool, is_chosen: bool, means: M) -> Element<M> {
    let (icon, name) = told(tool);

    Element::Button(Button {
        text: String::new(),
        icon: Some(icon),
        is_main: is_chosen,
        means: Some(means),
    })
    .told(name)
}

pub fn undo_and_redo<M>(drawing: &Drawing, undo: M, redo: M) -> [Element<M>; 2] {
    let board = drawing.board.as_ref();
    let can_undo = board.is_some_and(|board| board.can_undo());
    let can_redo = board.is_some_and(|board| board.can_redo());

    [
        Element::icon(Icon::Undo, can_undo.then_some(undo)).told("Undo (Ctrl+Z)"),
        Element::icon(Icon::Redo, can_redo.then_some(redo)).told("Redo (Ctrl+Shift+Z)"),
    ]
}

pub fn colours_and_strokes<M>(
    brush: &Brush,
    coloured: impl Fn(Rgb) -> M,
    stroked: impl Fn(Stroked) -> M,
) -> [Element<M>; 2] {
    const STROKES: [(&str, Stroked); 3] = [
        ("Thin", Stroked::Thin),
        ("Medium", Stroked::Medium),
        ("Thick", Stroked::Thick),
    ];

    let colours = colours();
    let setting = |control| Element::setting("", "", control, None);

    [
        setting(Setting::Colours {
            chosen: colours.iter().position(|colour| *colour == brush.colour),
            options: colours
                .into_iter()
                .map(|colour| (colour, coloured(colour)))
                .collect(),
        }),
        setting(Setting::Choice {
            chosen: STROKES
                .iter()
                .position(|(_, stroke)| *stroke == brush.thickness),
            options: STROKES
                .into_iter()
                .map(|(name, stroke)| (name.to_owned(), stroked(stroke)))
                .collect(),
        }),
    ]
}

pub fn text_field<M>(
    writing: &Writing,
    is_wide: bool,
    typed: impl Fn(String) -> M + 'static,
    entered: M,
) -> Element<M> {
    Element::Typing(Typing {
        key: format!("text-{}", writing.turn),
        text: writing.text.clone(),
        unless_typed: "Type, then press Enter".to_owned(),
        icon: Some(Icon::Font),
        takes_the_keys: true,
        is_wide,
        selects: None,
        typed: Rc::new(typed),
        entered: Some(entered),
    })
}

pub fn remember(brush: Brush) {
    thread::spawn(move || {
        let _ = Settings::change(|settings| {
            settings.pictures.colour = brush.colour;
            settings.pictures.stroke = brush.thickness;
        });
    });
}

const fn told(tool: Tool) -> (Icon, &'static str) {
    match tool {
        Tool::Crop => (Icon::Crop, "Crop"),
        Tool::Pen => (Icon::Pencil, "Pen"),
        Tool::Highlighter => (Icon::Marker, "Highlighter"),
        Tool::Line => (Icon::Segment, "Line"),
        Tool::Arrow => (Icon::Arrow, "Arrow"),
        Tool::Box => (Icon::Maximize, "Box"),
        Tool::Ellipse => (Icon::Ellipse, "Ellipse"),
        Tool::Text => (Icon::Font, "Text"),
        Tool::Number => (Icon::Numbered, "Numbered dot"),
        Tool::Pixelate => (Icon::Grid, "Pixelate"),
    }
}

fn colours() -> [Rgb; 9] {
    let accent = |accent: Accent| accent.seen_in(Appearance::Light, None);

    [
        Pictures::RED,
        accent(Accent::Orange),
        Rgb::new(0xff, 0xd6, 0x0a),
        accent(Accent::Green),
        accent(Accent::Blue),
        accent(Accent::Purple),
        accent(Accent::Pink),
        Rgb::new(0xff, 0xff, 0xff),
        Rgb::new(0, 0, 0),
    ]
}

impl From<Marking> for Tool {
    fn from(marking: Marking) -> Self {
        match marking {
            Marking::Pen => Self::Pen,
            Marking::Highlighter => Self::Highlighter,
            Marking::Line => Self::Line,
            Marking::Arrow => Self::Arrow,
            Marking::Box => Self::Box,
            Marking::Ellipse => Self::Ellipse,
            Marking::Text => Self::Text,
            Marking::Number => Self::Number,
            Marking::Pixelate => Self::Pixelate,
        }
    }
}
