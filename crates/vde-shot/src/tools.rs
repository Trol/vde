use std::thread;

use vde_core::Rgb;
use vde_toolkit::{
    Button, Element, Setting,
    config::{Filling, Marking, Pictures, Settings, Stroked},
    theme::{Accent, Appearance},
    widgets::Icon,
};

use crate::{
    drawing::Drawing,
    marks::{Brush, Tool},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    Colour(Rgb),
    Stroke(Stroked),
    Filling(Filling),
    Corners { is_rounded: bool },
}

pub fn all_of(pictures: &Pictures) -> Vec<Tool> {
    [Tool::Select]
        .into_iter()
        .chain(pictures.tools().into_iter().map(Tool::from))
        .collect()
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

pub fn options<M: Clone + 'static>(
    brush: &Brush,
    means: impl Fn(Turn) -> M + Copy,
) -> Vec<Element<M>> {
    const STROKES: [(&str, Stroked); 3] = [
        ("Thin", Stroked::Thin),
        ("Medium", Stroked::Medium),
        ("Thick", Stroked::Thick),
    ];
    const FILLINGS: [(&str, Filling); 3] = [
        ("Outline", Filling::Outline),
        ("Filled", Filling::Filled),
        ("Tinted", Filling::Tinted),
    ];
    const CORNERS: [(&str, bool); 2] = [("Square", false), ("Round", true)];

    let colours = colours();
    let mut options = vec![Element::setting(
        "",
        "",
        Setting::Colours {
            chosen: colours.iter().position(|colour| *colour == brush.colour),
            options: colours
                .into_iter()
                .map(|colour| (colour, means(Turn::Colour(colour))))
                .collect(),
        },
        None,
    )];

    options.push(choice(&STROKES, brush.thickness, |stroke| {
        means(Turn::Stroke(stroke))
    }));

    if matches!(brush.tool, Tool::Box | Tool::Ellipse) {
        options.push(choice(&FILLINGS, brush.filling, |filling| {
            means(Turn::Filling(filling))
        }));
    }

    if brush.tool == Tool::Box {
        options.push(choice(&CORNERS, brush.is_rounded, |is_rounded| {
            means(Turn::Corners { is_rounded })
        }));
    }

    options
}

fn choice<T: Copy + PartialEq, M>(
    options: &[(&str, T)],
    now: T,
    means: impl Fn(T) -> M,
) -> Element<M> {
    let control = Setting::Choice {
        chosen: options.iter().position(|(_, value)| *value == now),
        options: options
            .iter()
            .map(|(name, value)| ((*name).to_owned(), means(*value)))
            .collect(),
    };

    Element::setting("", "", control, None)
}

impl Turn {
    pub fn make(self, brush: &mut Brush) {
        match self {
            Self::Colour(colour) => brush.colour = colour,
            Self::Stroke(stroke) => brush.thickness = stroke,
            Self::Filling(filling) => brush.filling = filling,
            Self::Corners { is_rounded } => brush.is_rounded = is_rounded,
        }
    }
}

pub fn remember(brush: Brush) {
    thread::spawn(move || {
        let _ = Settings::change(|settings| {
            settings.pictures.colour = brush.colour;
            settings.pictures.stroke = brush.thickness;
            settings.pictures.filling = brush.filling;
            settings.pictures.is_rounded = brush.is_rounded;
        });
    });
}

const fn told(tool: Tool) -> (Icon, &'static str) {
    match tool {
        Tool::Select => (Icon::Pointer, "Move and change"),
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
