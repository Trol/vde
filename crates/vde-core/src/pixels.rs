use std::{fmt, ops::Deref, sync::Arc};

use crate::Size;

#[derive(Clone, PartialEq, Eq)]
pub struct Pixels {
    pub size: Size,
    pub bytes: Vec<u8>,
}

#[derive(Clone)]
pub struct Picture(Arc<Pixels>);

impl Pixels {
    pub const BYTES_OF_ONE: usize = 4;

    pub fn clear(size: Size) -> Self {
        let count = size.width.max(0) as usize * size.height.max(0) as usize;

        Self {
            size,
            bytes: vec![0; count * Self::BYTES_OF_ONE],
        }
    }

    pub fn is_opaque(&self) -> bool {
        self.bytes
            .as_chunks()
            .0
            .iter()
            .all(|[.., alpha]: &[u8; 4]| *alpha == u8::MAX)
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
        Self(Arc::new(pixels))
    }
}

impl Deref for Picture {
    type Target = Pixels;

    fn deref(&self) -> &Pixels {
        &self.0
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
        self.0.fmt(formatter)
    }
}

impl Picture {
    pub fn number(&self) -> usize {
        Arc::as_ptr(&self.0).addr()
    }

    pub fn is_used_elsewhere(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }
}

#[cfg(test)]
mod tests {
    use super::{Picture, Pixels};
    use crate::Size;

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
