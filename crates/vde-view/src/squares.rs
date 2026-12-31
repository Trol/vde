use std::{cell::RefCell, rc::Rc};

use vde_core::{Picture, Pixels, Rgb, Size};
use vde_toolkit::{
    Pen,
    widgets::{Rect, Shape},
};

const SIDE: f32 = 8.0;
const ON_A_TILE: i32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    side: i32,
    colours: [Rgb; 2],
}

thread_local! {
    static DRAWN: RefCell<Option<(Look, Picture)>> = const { RefCell::new(None) };
}

pub fn behind_a_picture() -> Pen {
    Rc::new(|picture, on| {
        let look = Look {
            side: on.of(SIDE).round().max(1.0) as i32,
            colours: [on.wear.ground, on.wear.lifted],
        };
        let tile = tile_of(look);
        let step = tile.size.width as f32;

        let mut y = picture.y;

        while y < picture.bottom() {
            let mut x = picture.x;

            while x < picture.right() {
                on.shapes.push(Shape::Picture {
                    rect: Rect::new(x, y, step, step),
                    picture: tile.clone(),
                    opacity: 1.0,
                });
                x += step;
            }

            y += step;
        }
    })
}

fn tile_of(look: Look) -> Picture {
    DRAWN.with_borrow_mut(|drawn| match drawn {
        Some((known, tile)) if *known == look => tile.clone(),

        _ => {
            let tile = Picture::from(squares(look));

            *drawn = Some((look, tile.clone()));
            tile
        }
    })
}

fn squares(Look { side, colours }: Look) -> Pixels {
    let across = side * ON_A_TILE;
    let mut tile = Pixels::clear(Size {
        width: across,
        height: across,
    });

    for (place, pixel) in (0..).zip(tile.bytes.as_chunks_mut::<4>().0) {
        let (x, y): (i32, i32) = (place % across, place / across);

        let colour = colours[((x / side + y / side) % 2) as usize];

        *pixel = [colour.blue, colour.green, colour.red, u8::MAX];
    }

    tile
}
