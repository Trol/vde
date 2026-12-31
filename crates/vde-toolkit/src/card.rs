use vde_core::{Picture, Pixels, Size};
use vde_render::Renderer;
use vde_widgets::{Ink, Measure, Rect, Shape, Sketch, Tiles, Wear};

use crate::{error::Result, mirror::Mirror, offscreen::drawn};

const WIDE: f32 = 232.0;
const HEAD: f32 = 34.0;
const LINE: f32 = 18.0;
const AROUND_THE_SHEET: f32 = 8.0;
const AROUND_THE_CARD: f32 = 24.0;
const CORNER: f32 = 10.0;
const ASIDE: f32 = 12.0;
const BETWEEN: f32 = 8.0;
const ICON: f32 = 16.0;
const UNSAVED: f32 = 8.0;
const LINES: usize = 4;
const FINER: f32 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub(crate) title: String,
    pub(crate) icon: Option<Picture>,
    pub(crate) lines: Vec<String>,
    pub(crate) is_unsaved: bool,
    pub(crate) grab: f32,
}

impl Card {
    pub(crate) fn size(&self, measure: &Measure) -> (f32, f32) {
        let head = head_of(measure);
        let lines = self.lines.len().min(LINES);
        let sheet = if lines == 0 {
            0.0
        } else {
            measure.of(LINE) * lines as f32 + measure.of(AROUND_THE_SHEET) * 2.0
        };

        (measure.of(WIDE), head + sheet)
    }

    pub(crate) fn drawn(&self, wear: &Wear, measure: &Measure) -> Vec<Shape> {
        let mut on = Sketch::new(wear, measure);

        let around = on.of(AROUND_THE_CARD);
        let (width, height) = self.size(measure);
        let card = Rect::new(around, around, width, height);
        let corner = on.of(CORNER);
        let head = Rect {
            height: head_of(measure),
            ..card
        };

        on.card(card, wear.ground, corner);
        on.fill(head, wear.bar, corner);

        if !self.lines.is_empty() {
            let foot = Rect {
                y: head.bottom() - corner,
                height: corner,
                ..head
            };
            let thin = on.thin();

            on.fill(foot, wear.bar, 0.0);
            on.fill(
                Rect {
                    y: head.bottom(),
                    height: thin,
                    ..head
                },
                wear.line,
                0.0,
            );
        }

        let mut left = head.x + on.of(ASIDE);
        let mut right = head.right() - on.of(ASIDE);

        if let Some(icon) = &self.icon {
            let side = on.of(ICON);

            on.picture(
                Rect::new(left, head.y + (head.height - side) / 2.0, side, side),
                icon,
            );
            left += side + on.of(BETWEEN);
        }

        if self.is_unsaved {
            let side = on.of(UNSAVED);
            let dot = Rect::new(
                right - side,
                head.y + (head.height - side) / 2.0,
                side,
                side,
            );

            on.fill(dot, wear.accent_ink, side / 2.0);
            right = dot.x - on.of(BETWEEN);
        }

        let title = Rect {
            x: left,
            width: (right - left).max(0.0),
            ..head
        };

        on.left(title, &self.title, Ink::of(wear.text, wear.bar).bold());

        for (place, line) in self.lines.iter().take(LINES).enumerate() {
            let rect = Rect::new(
                card.x + on.of(ASIDE),
                head.bottom() + on.of(AROUND_THE_SHEET) + on.of(LINE) * place as f32,
                card.width - on.of(ASIDE) * 2.0,
                on.of(LINE),
            );

            on.left(rect, line, Ink::of(wear.faint, wear.ground).small());
        }

        let thin = on.thin();

        on.border(card, wear.line, corner, thin);
        on.shapes
    }

    pub(crate) fn pictured(
        &self,
        renderer: &Renderer,
        wear: &Wear,
        is_leftward: bool,
    ) -> Result<(Pixels, (i32, i32))> {
        let measure = renderer.letters().measure(FINER);
        let (width, height) = self.size(&measure);
        let around = measure.of(AROUND_THE_CARD);
        let size = Size {
            width: even(width + around * 2.0),
            height: even(height + around * 2.0),
        };
        let mut shapes = self.drawn(wear, &measure);

        if is_leftward {
            shapes = Mirror::for_window(true, size.width as f32).shapes(&shapes, &measure);
        }

        let mut pixels = drawn(
            renderer,
            &shapes,
            &Tiles::NONE,
            (0.0, 0.0),
            (size.width, size.height),
            FINER,
        )?;

        for pixel in pixels.bytes.as_chunks_mut::<{ Pixels::BYTES_OF_ONE }>().0 {
            let whole = u16::from(pixel[3]);

            if whole > 0 && whole < 255 {
                for part in &mut pixel[..3] {
                    *part = (u16::from(*part) * 255 / whole).min(255) as u8;
                }
            }
        }

        let grab = self.grab.clamp(measure.of(ASIDE) / FINER, WIDE - ASIDE);
        let from_the_left = (around / FINER + grab).round() as i32;
        let across = if is_leftward {
            size.width / FINER as i32 - from_the_left
        } else {
            from_the_left
        };
        let down = ((around + head_of(&measure) / 2.0) / FINER).round() as i32;

        Ok((pixels, (-across, -down)))
    }
}

fn head_of(measure: &Measure) -> f32 {
    measure
        .of(HEAD)
        .max(measure.plain.height + measure.of(10.0))
}

fn even(length: f32) -> i32 {
    (length / FINER).ceil() as i32 * FINER as i32
}
