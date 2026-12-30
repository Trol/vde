use vde_core::{Picture, Rgb};
use vde_toolkit::widgets::{Ink, Rect, Sketch};

use crate::{part::colour_at, placing};

pub fn draw(
    screen: Rect,
    on: &mut Sketch<'_>,
    picture: &Picture,
    (x, y): (i32, i32),
    pointer: (f32, f32),
) {
    const REACH: i32 = 8;
    const SIDE: f32 = 8.0;
    const TOLD: f32 = 30.0;
    const ASIDE: f32 = 9.0;
    const SAMPLE: f32 = 10.0;
    const ROUND: f32 = 12.0;

    let Some([red, green, blue]) = colour_at(picture, (x, y)) else {
        return;
    };
    let side = on.of(SIDE).round().max(1.0);
    let across = side * (2 * REACH + 1) as f32;
    let told = on.of(TOLD).round();
    let thin = on.thin().round();
    let size = (across + 2.0 * thin, across + told + 2.0 * thin);
    let (left, top) = placing::of_the_loupe(pointer, screen, size, on.measure);
    let card = Rect::new(left, top, size.0, size.1);
    let glass = Rect::new(left + thin, top + thin, across, across);
    let wear = *on.wear;

    on.card(card, wear.ground, on.of(ROUND));

    for down in -REACH..=REACH {
        for right in -REACH..=REACH {
            if let Some([red, green, blue]) = colour_at(picture, (x + right, y + down)) {
                let cell = Rect::new(
                    glass.x + (right + REACH) as f32 * side,
                    glass.y + (down + REACH) as f32 * side,
                    side,
                    side,
                );

                on.fill(cell, Rgb::new(red, green, blue), 0.0);
            }
        }
    }

    let middle = Rect::new(
        glass.x + REACH as f32 * side,
        glass.y + REACH as f32 * side,
        side,
        side,
    );
    let in_the_middle = ((side - thin) / 2.0).floor();

    for line in [
        Rect::new(middle.x + in_the_middle, glass.y, thin, middle.y - glass.y),
        Rect::new(
            middle.x + in_the_middle,
            middle.bottom(),
            thin,
            glass.bottom() - middle.bottom(),
        ),
        Rect::new(glass.x, middle.y + in_the_middle, middle.x - glass.x, thin),
        Rect::new(
            middle.right(),
            middle.y + in_the_middle,
            glass.right() - middle.right(),
            thin,
        ),
    ] {
        on.faded(line, wear.accent, 0.8, 0.0);
    }

    on.border(middle.inset(-thin), wear.text, 0.0, thin);

    let row = Rect::new(
        glass.x + on.of(ASIDE),
        glass.bottom(),
        across - 2.0 * on.of(ASIDE),
        told,
    );
    let small = Ink::of(wear.text, wear.ground).small();

    on.left(row, &format!("{x}, {y}"), small);

    let colour = format!("#{red:02x}{green:02x}{blue:02x}");
    let written = on.right(row, &colour, Ink::of(wear.faint, wear.ground).small());
    let sample = on.of(SAMPLE).round();
    let at = Rect::new(
        (row.right() - written - on.of(ASIDE / 1.5) - sample).round(),
        (row.y + (row.height - sample) / 2.0).round(),
        sample,
        sample,
    );

    on.fill(at, Rgb::new(red, green, blue), on.of(3.0));
    on.border(at, wear.line, on.of(3.0), thin);
}
