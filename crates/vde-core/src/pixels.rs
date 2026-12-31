use std::{fmt, ops::Deref, sync::Arc};

use crate::{Rect, Size};

#[derive(Clone, PartialEq, Eq)]
pub struct Pixels {
    pub size: Size,
    pub bytes: Vec<u8>,
}

#[derive(Clone)]
pub struct Picture(Arc<Shown>);

struct Shown {
    pixels: Pixels,
    drawing: Option<Drawing>,
}

pub struct Drawing {
    pub fitted: &'static [i32],
    pub draw: Box<dyn Fn(i32) -> Option<Pixels> + Send + Sync>,
}

impl Pixels {
    pub const BYTES_OF_ONE: usize = 4;

    pub fn clear(size: Size) -> Self {
        let count = size.width.max(0) as usize * size.height.max(0) as usize;

        Self {
            size,
            bytes: vec![0; count * Self::BYTES_OF_ONE],
        }
    }

    #[must_use]
    pub fn made_opaque(&self) -> Self {
        let mut opaque = self.clone();

        for [.., alpha] in opaque.bytes.as_chunks_mut::<4>().0 {
            *alpha = u8::MAX;
        }

        opaque
    }

    pub fn is_opaque(&self) -> bool {
        self.bytes
            .as_chunks()
            .0
            .iter()
            .all(|[.., alpha]: &[u8; 4]| *alpha == u8::MAX)
    }

    #[must_use]
    pub fn cut(&self, part: Rect) -> Self {
        let mut cut = Self::clear(part.size);
        let row = part.size.width.max(0) as usize * Self::BYTES_OF_ONE;
        let whole = self.size.width.max(0) as usize * Self::BYTES_OF_ONE;

        if row == 0 {
            return cut;
        }

        for (at, to) in cut.bytes.chunks_exact_mut(row).enumerate() {
            let from =
                (part.origin.y as usize + at) * whole + part.origin.x as usize * Self::BYTES_OF_ONE;

            to.copy_from_slice(&self.bytes[from..from + row]);
        }

        cut
    }

    #[must_use]
    pub fn halved(&self) -> Self {
        let mut half = Self::clear(Size {
            width: (self.size.width + 1) / 2,
            height: (self.size.height + 1) / 2,
        });
        let whole = self.size.width.max(0) as usize * Self::BYTES_OF_ONE;
        let row = half.size.width.max(0) as usize * Self::BYTES_OF_ONE;

        if whole == 0 || row == 0 {
            return half;
        }

        for (two, to) in self
            .bytes
            .chunks(2 * whole)
            .zip(half.bytes.chunks_exact_mut(row))
        {
            let (upper, lower) = two.split_at(whole);
            let lower = if lower.is_empty() { upper } else { lower };

            for ((upper, lower), to) in upper
                .as_chunks::<8>()
                .0
                .iter()
                .zip(lower.as_chunks::<8>().0)
                .zip(to.as_chunks_mut::<4>().0)
            {
                *to = std::array::from_fn(|part| {
                    let sum = u16::from(upper[part])
                        + u16::from(upper[part + 4])
                        + u16::from(lower[part])
                        + u16::from(lower[part + 4]);

                    ((sum + 2) / 4) as u8
                });
            }

            if !whole.is_multiple_of(2 * Self::BYTES_OF_ONE) {
                let last = whole - Self::BYTES_OF_ONE;

                for part in 0..Self::BYTES_OF_ONE {
                    let sum = u16::from(upper[last + part]) + u16::from(lower[last + part]);

                    to[row - Self::BYTES_OF_ONE + part] = sum.div_ceil(2) as u8;
                }
            }
        }

        half
    }
}

impl fmt::Debug for Pixels {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Pixels")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl From<Pixels> for Picture {
    fn from(pixels: Pixels) -> Self {
        Self(Arc::new(Shown {
            pixels,
            drawing: None,
        }))
    }
}

impl Deref for Picture {
    type Target = Pixels;

    fn deref(&self) -> &Pixels {
        &self.0.pixels
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Picture {}

impl fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.pixels.fmt(formatter)
    }
}

impl Picture {
    pub fn of_a_drawing(side: i32, drawing: Drawing) -> Option<Self> {
        Some(Self(Arc::new(Shown {
            pixels: (drawing.draw)(side)?,
            drawing: Some(drawing),
        })))
    }

    pub fn is_a_drawing(&self) -> bool {
        self.0.drawing.is_some()
    }

    pub fn drawn_at(&self, side: i32) -> Option<Pixels> {
        (self.0.drawing.as_ref()?.draw)(side)
    }

    pub fn fitted_side_near(&self, side: f32) -> f32 {
        const NEAR: f32 = 2.0;

        let fitted = self
            .0
            .drawing
            .iter()
            .flat_map(|drawing| drawing.fitted)
            .map(|fitted| *fitted as f32)
            .min_by(|one, other| (one - side).abs().total_cmp(&(other - side).abs()));

        fitted
            .filter(|fitted| (fitted - side).abs() <= NEAR)
            .unwrap_or(side)
    }

    pub fn number(&self) -> usize {
        Arc::as_ptr(&self.0).addr()
    }

    pub fn is_used_elsewhere(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }
}

#[cfg(test)]
mod tests {
    use super::{Drawing, Picture, Pixels};
    use crate::Size;

    #[test]
    fn a_drawing_takes_the_nearest_side_it_was_fitted_to_and_other_pictures_any() {
        let square = |side| {
            Pixels::clear(Size {
                width: side,
                height: side,
            })
        };
        let drawn = Picture::of_a_drawing(
            64,
            Drawing {
                fitted: &[20, 24],
                draw: Box::new(move |side| Some(square(side))),
            },
        )
        .unwrap();
        let plain = Picture::from(square(64));

        assert_eq!(drawn.fitted_side_near(23.0), 24.0);
        assert_eq!(drawn.fitted_side_near(18.0), 20.0);
        assert_eq!(drawn.fitted_side_near(46.0), 46.0);
        assert_eq!(drawn.drawn_at(24), Some(square(24)));
        assert_eq!(plain.fitted_side_near(23.0), 23.0);
        assert_eq!(plain.drawn_at(24), None);
    }

    #[test]
    fn a_picture_is_equal_to_its_copies_alone() {
        let pixels = Pixels::clear(Size {
            width: 2,
            height: 1,
        });
        let picture = Picture::from(pixels.clone());

        assert!(!picture.is_used_elsewhere());

        let copy = picture.clone();

        assert_eq!(picture, copy);
        assert!(picture.is_used_elsewhere());
        assert_ne!(picture, Picture::from(pixels.clone()));
        assert!(!pixels.is_opaque());
        assert_eq!(pixels.bytes.len(), 8);
    }
}
