use vde_core::{Point, Rect, Rgba, Seen};
use vde_text::Style;

use crate::picture::Picture;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quad {
    pub area: Rect,
    pub colour: Rgba,
    pub corner: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub origin: Point,
    pub text: String,
    pub style: Style,
    pub colour: Rgba,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub area: Rect,
    pub seen: Seen,
    pub picture: Picture,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Quad(Quad),
    Image(Image),
    Words(Words),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    items: Vec<Item>,
}

impl Scene {
    pub fn quad(&mut self, quad: Quad) {
        if !quad.area.is_empty() && quad.colour.alpha > 0 {
            self.items.push(Item::Quad(quad));
        }
    }

    pub fn image(&mut self, image: Image) {
        if !image.area.is_empty() {
            self.items.push(Item::Image(image));
        }
    }

    pub fn words(&mut self, words: Words) {
        if !words.text.is_empty() {
            self.items.push(Item::Words(words));
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Rect, Rgba};

    use super::{Quad, Scene};

    #[test]
    fn what_cannot_be_seen_is_not_kept() {
        let seen = Quad {
            area: Rect::new(0, 0, 10, 10),
            colour: Rgba::opaque(1, 2, 3),
            corner: 0,
        };
        let empty = Quad {
            area: Rect::new(0, 0, 0, 10),
            ..seen.clone()
        };
        let clear = Quad {
            colour: Rgba {
                alpha: 0,
                ..seen.colour
            },
            ..seen.clone()
        };

        let mut scene = Scene::default();

        scene.quad(seen);
        scene.quad(empty);
        scene.quad(clear);

        assert_eq!(scene.items().len(), 1);
    }
}
