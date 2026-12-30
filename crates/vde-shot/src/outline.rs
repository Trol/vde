use std::rc::Rc;

use vde_core::{Rect, Size};
use vde_toolkit::{
    Element, Lettered, Written,
    widgets::{self, Sketch},
};

use crate::{
    drawing::{Drawing, Shown},
    marks::At,
    things::Area,
};

const RIM: f32 = 1.5;

#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub picture: Rect,
    pub on_the_screen: widgets::Rect,
}

impl Scene {
    fn point(&self, at: At) -> (f32, f32) {
        let Size { width, height } = self.picture.size;
        let across = self.on_the_screen.width / width.max(1) as f32;
        let down = self.on_the_screen.height / height.max(1) as f32;

        (
            self.on_the_screen.x + (at.x - self.picture.origin.x as f32) * across,
            self.on_the_screen.y + (at.y - self.picture.origin.y as f32) * down,
        )
    }

    fn area(&self, area: Area) -> widgets::Rect {
        let (left, top) = self.point(area.from);
        let (right, bottom) = self.point(area.to);

        widgets::Rect::new(
            left.round(),
            top.round(),
            (right - left).round(),
            (bottom - top).round(),
        )
    }
}

pub fn draw(shown: &Shown, scene: Scene, on: &mut Sketch<'_>) {
    const HANDLE: f32 = 9.0;
    const SEEN_THROUGH: f32 = 0.35;

    let accent = on.wear.accent;
    let ground = on.wear.ground;
    let rim = on.of(RIM).max(1.0);

    for area in &shown.selected {
        on.faded(scene.area(*area), accent, SEEN_THROUGH, 0.0);
    }

    if let Some(around) = shown.around {
        let radius = if shown.grips.is_empty() {
            on.of(4.0)
        } else {
            0.0
        };

        on.border(scene.area(around), accent, radius, rim);
    }

    for grip in &shown.grips {
        let (x, y) = scene.point(*grip);
        let side = on.of(HANDLE).round();
        let handle = widgets::Rect::new(
            (x - side / 2.0).round(),
            (y - side / 2.0).round(),
            side,
            side,
        );

        on.fill(handle, ground, side / 2.0);
        on.fill(handle.inset(rim), accent, side / 2.0 - rim);
    }

    if let Some(caret) = shown.caret {
        on.fill(caret_of(caret, scene, on.of(2.0).max(1.0)), accent, 0.0);
    }
}

pub fn typed_on<M: Clone + 'static>(
    drawing: &Drawing,
    below: Element<M>,
    scene: impl Fn(widgets::Rect) -> Scene + 'static,
    written: impl Fn(Written) -> M + 'static,
    entered: M,
) -> Element<M> {
    let (Some(writing), Some(caret)) = (&drawing.writing, drawing.shown().caret) else {
        return below;
    };

    Element::Lettered(
        Lettered {
            key: format!("words-{}", writing.turn),
            field: writing.field.clone(),
            caret: Rc::new(move |rect| caret_of(caret, scene(rect), 1.0)),
            written: Rc::new(written),
            entered,
        },
        Box::new(below),
    )
}

fn caret_of(caret: Area, scene: Scene, width: f32) -> widgets::Rect {
    widgets::Rect {
        width,
        ..scene.area(caret)
    }
}
