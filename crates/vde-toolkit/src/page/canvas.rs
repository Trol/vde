use std::collections::HashMap;

use vde_core::Size;
use vde_widgets::{Rect, Shape};

use super::{Deed, Pen};
use crate::element::{Canvas, Piece};

pub type Canvases = HashMap<String, Seeing>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seeing {
    pub size: Size,
    pub zoom: f32,
    pub middle: (f32, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Easel {
    pub key: String,
    pub view: Rect,
    pub picture: Rect,
    pub seeing: Seeing,
}

impl Seeing {
    pub const fn fitted(size: Size) -> Self {
        Self {
            size,
            zoom: 1.0,
            middle: (0.5, 0.5),
        }
    }
}

impl Easel {
    pub fn laid(key: &str, view: Rect, seeing: Seeing) -> Self {
        let scale = fitted(view, seeing.size) * seeing.zoom;
        let (width, height) = (
            (seeing.size.width as f32 * scale).round(),
            (seeing.size.height as f32 * scale).round(),
        );

        let picture = Rect::new(
            along(view.x, view.width, width, seeing.middle.0),
            along(view.y, view.height, height, seeing.middle.1),
            width,
            height,
        );

        Self {
            key: key.to_owned(),
            view,
            picture,
            seeing,
        }
    }

    pub fn zoomed(&self, (x, y): (f32, f32), notches: f32) -> Seeing {
        const A_NOTCH: f32 = 1.25;
        const LARGEST_SCALE: f32 = 8.0;

        let fitted = fitted(self.view, self.seeing.size);
        let most = (LARGEST_SCALE / fitted).max(1.0);
        let zoom = (self.seeing.zoom * A_NOTCH.powf(notches)).clamp(1.0, most);

        let kept = |at: f32, from: f32, length: f32, view: (f32, f32), size: i32| {
            let share = ((at - from) / length.max(1.0)).clamp(0.0, 1.0);
            let longer = size as f32 * fitted * zoom;

            let middle = (view.0 + view.1 / 2.0 - (at - share * longer)) / longer.max(1.0);

            within(middle, view.1, longer)
        };
        let Size { width, height } = self.seeing.size;

        Seeing {
            zoom,
            middle: (
                kept(
                    x,
                    self.picture.x,
                    self.picture.width,
                    (self.view.x, self.view.width),
                    width,
                ),
                kept(
                    y,
                    self.picture.y,
                    self.picture.height,
                    (self.view.y, self.view.height),
                    height,
                ),
            ),
            ..self.seeing
        }
    }

    pub fn panned(&self, (across, down): (f32, f32)) -> Seeing {
        let (x, y) = self.seeing.middle;
        let moved = |middle: f32, by: f32, view: f32, length: f32| {
            within(
                within(middle, view, length) + by / length.max(1.0),
                view,
                length,
            )
        };

        Seeing {
            middle: (
                moved(x, across, self.view.width, self.picture.width),
                moved(y, down, self.view.height, self.picture.height),
            ),
            ..self.seeing
        }
    }

    pub fn scale(&self) -> f32 {
        self.picture.width / self.seeing.size.width.max(1) as f32
    }

    pub fn placed(&self, piece: vde_core::Rect) -> Rect {
        let Size { width, height } = self.seeing.size;
        let across = |at: i32| {
            (self.picture.x + at as f32 * self.picture.width / width.max(1) as f32).round()
        };
        let down = |at: i32| {
            (self.picture.y + at as f32 * self.picture.height / height.max(1) as f32).round()
        };

        let (left, top) = (across(piece.origin.x), down(piece.origin.y));

        Rect::new(
            left,
            top,
            across(piece.right()) - left,
            down(piece.bottom()) - top,
        )
    }
}

fn fitted(view: Rect, size: Size) -> f32 {
    (view.width / size.width.max(1) as f32)
        .min(view.height / size.height.max(1) as f32)
        .clamp(f32::EPSILON, 1.0)
}

fn within(middle: f32, view: f32, length: f32) -> f32 {
    if length <= view {
        0.5
    } else {
        let half = view / 2.0 / length;

        middle.clamp(half, 1.0 - half)
    }
}

fn along(from: f32, view: f32, length: f32, middle: f32) -> f32 {
    (from + view / 2.0 - within(middle, view, length) * length).round()
}

fn halved_to(piece: &Piece, scale: f32) -> Option<&vde_core::Picture> {
    let wanted = (1.0 / scale.max(f32::EPSILON)).log2().floor().max(0.0) as usize;
    let last = piece.halvings.len().checked_sub(1)?;

    piece.halvings.get(wanted.min(last))
}

impl<M: Clone> Pen<'_, '_, M> {
    pub(super) fn draw_a_canvas(&mut self, canvas: &Canvas<M>, rect: Rect, who: u64) {
        let seeing = self
            .look
            .canvases
            .get(&canvas.key)
            .copied()
            .filter(|seeing| seeing.size == canvas.size)
            .unwrap_or(Seeing::fitted(canvas.size));
        let easel = Easel::laid(&canvas.key, rect, seeing);
        let picture = easel.picture;
        let shown = picture.shared_with(&rect);
        let outer = self.on.clip_within(rect);
        let island = self.on.island_within(rect);
        let (thin, line) = (self.on.thin(), self.on.wear.line);

        self.on.border(picture.inset(-thin), line, 0.0, thin);

        let within = self.on.clip_within(picture);

        for piece in canvas.pieces.iter() {
            let placed = easel.placed(piece.at);
            let part = placed.shared_with(&shown);

            if part.width <= 0.0 || part.height <= 0.0 {
                continue;
            }

            if let Some(halving) = halved_to(piece, easel.scale()) {
                self.on.shapes.push(Shape::Picture {
                    rect: placed,
                    picture: halving.clone(),
                    opacity: 1.0,
                });
            }
        }

        self.on.clip_to(within);

        if let Some(over) = &canvas.over {
            over(picture, self.on);
        }

        self.on.island_to(island);
        self.on.clip_to(outer);
        self.easels.push((who, easel));

        if shown.width > 0.0 && shown.height > 0.0 {
            let deed = Deed::Stroke {
                area: picture,
                said: canvas.stroked.clone(),
            };

            self.target(who, shown, deed, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use vde_core::Size;
    use vde_widgets::Rect;

    use super::{Easel, Seeing};

    const VIEW: Rect = Rect::new(100.0, 50.0, 400.0, 300.0);

    fn size(width: i32, height: i32) -> Size {
        Size { width, height }
    }

    #[test]
    fn a_large_picture_is_fitted_and_a_small_one_is_not_blown_up() {
        let large = Easel::laid("a", VIEW, Seeing::fitted(size(1600, 800)));
        let small = Easel::laid("a", VIEW, Seeing::fitted(size(40, 20)));

        assert_eq!(large.picture, Rect::new(100.0, 100.0, 400.0, 200.0));
        assert_eq!(large.scale(), 0.25);
        assert_eq!(small.picture, Rect::new(280.0, 190.0, 40.0, 20.0));
        assert_eq!(
            large.placed(vde_core::Rect::new(800, 400, 256, 256)),
            Rect::new(300.0, 200.0, 64.0, 64.0)
        );
    }

    #[test]
    fn zooming_keeps_what_is_under_the_pointer_where_it_is() {
        let fitted = Easel::laid("a", VIEW, Seeing::fitted(size(1600, 1200)));
        let at = (200.0, 125.0);
        let under = |easel: &Easel| {
            (
                (at.0 - easel.picture.x) / easel.scale(),
                (at.1 - easel.picture.y) / easel.scale(),
            )
        };

        let closer = Easel::laid("a", VIEW, fitted.zoomed(at, 4.0));
        let back = Easel::laid("a", VIEW, closer.zoomed(at, -40.0));
        let closest = Easel::laid("a", VIEW, fitted.zoomed(at, 100.0));

        assert!((under(&closer).0 - under(&fitted).0).abs() < 4.0);
        assert!((under(&closer).1 - under(&fitted).1).abs() < 4.0);
        assert!(closer.picture.width > 2.0 * VIEW.width);
        assert_eq!(back.picture, fitted.picture);
        assert_eq!(closest.scale(), 8.0);
    }

    #[test]
    fn a_picture_is_panned_no_further_than_its_edges() {
        let fitted = Easel::laid("a", VIEW, Seeing::fitted(size(1600, 1200)));
        let closer = Easel::laid("a", VIEW, fitted.zoomed((300.0, 200.0), 8.0));

        let right = Easel::laid("a", VIEW, closer.panned((1e6, 1e6)));
        let left = Easel::laid("a", VIEW, right.panned((-10.0, 0.0)));

        assert_eq!(fitted.panned((50.0, 50.0)), fitted.seeing);
        assert_eq!(right.picture.right(), VIEW.right());
        assert_eq!(right.picture.bottom(), VIEW.bottom());
        assert_eq!(left.picture.x, right.picture.x + 10.0);
    }
}
