use vde_core::{Point, Rect, Size};
use vde_render::{Quad, Scene, Words};
use vde_text::{Ruler, Style};
use vde_theme::Theme;

use crate::element::Element;

const GAP: i32 = 8;
const PADDING: i32 = 8;

pub struct Frame<M> {
    scene: Scene,
    targets: Vec<(Rect, M)>,
}

impl<M> Frame<M> {
    pub fn laid_out(root: Element<M>, area: Rect, theme: &Theme, ruler: &dyn Ruler) -> Self {
        let mut frame = Self {
            scene: Scene::default(),
            targets: Vec::new(),
        };

        frame.scene.quad(Quad {
            area,
            colour: theme.ground,
            corner: 0,
        });
        frame.place(root, area.inset(PADDING).origin, theme, ruler);

        frame
    }

    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn pressed(&self, point: Point) -> Option<&M> {
        self.targets
            .iter()
            .rev()
            .find(|(area, _)| area.holds(point))
            .map(|(_, message)| message)
    }

    fn place(
        &mut self,
        element: Element<M>,
        origin: Point,
        theme: &Theme,
        ruler: &dyn Ruler,
    ) -> Size {
        match element {
            Element::Label { text, style } => {
                let size = size_of_words(&text, style, ruler);

                self.scene.words(Words {
                    origin,
                    text,
                    style,
                    colour: theme.ink,
                });

                size
            }

            Element::Button { text, message } => {
                let style = Style::BODY;
                let words = size_of_words(&text, style, ruler);
                let size = Size {
                    width: words.width + 2 * PADDING,
                    height: words.height + 2 * PADDING,
                };
                let area = Rect { origin, size };

                self.scene.quad(Quad {
                    area,
                    colour: theme.accent,
                    corner: theme.corner,
                });
                self.scene.words(Words {
                    origin: area.inset(PADDING).origin,
                    text,
                    style,
                    colour: theme.on_accent,
                });
                self.targets.push((area, message));

                size
            }

            Element::Row(children) => {
                let mut taken = Size::default();

                for child in children {
                    let start = after(taken.width);
                    let at = Point {
                        x: origin.x + start,
                        y: origin.y,
                    };
                    let size = self.place(child, at, theme, ruler);

                    taken.width = start + size.width;
                    taken.height = taken.height.max(size.height);
                }

                taken
            }

            Element::Column(children) => {
                let mut taken = Size::default();

                for child in children {
                    let start = after(taken.height);
                    let at = Point {
                        x: origin.x,
                        y: origin.y + start,
                    };
                    let size = self.place(child, at, theme, ruler);

                    taken.width = taken.width.max(size.width);
                    taken.height = start + size.height;
                }

                taken
            }
        }
    }
}

const fn after(taken: i32) -> i32 {
    if taken == 0 { 0 } else { taken + GAP }
}

fn size_of_words(text: &str, style: Style, ruler: &dyn Ruler) -> Size {
    Size {
        width: ruler.width_of(text, style),
        height: i32::from(style.height),
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Point, Rect};
    use vde_text::{Ruler, Style};
    use vde_theme::{Appearance, Theme};

    use super::Frame;
    use crate::element::Element;

    struct TenWide;

    impl Ruler for TenWide {
        fn width_of(&self, text: &str, _: Style) -> i32 {
            i32::try_from(text.chars().count()).unwrap() * 10
        }
    }

    fn laid_out(root: Element<u8>) -> Frame<u8> {
        Frame::laid_out(
            root,
            Rect::new(0, 0, 200, 200),
            &Theme::of(Appearance::Dark),
            &TenWide,
        )
    }

    #[test]
    fn a_press_reaches_the_button_under_it_and_no_other() {
        let frame = laid_out(Element::Column(vec![
            Element::label("ab"),
            Element::Row(vec![Element::button("a", 1), Element::button("b", 2)]),
        ]));

        assert_eq!(frame.pressed(Point { x: 10, y: 10 }), None);
        assert_eq!(frame.pressed(Point { x: 10, y: 40 }), Some(&1));
        assert_eq!(frame.pressed(Point { x: 38, y: 40 }), None);
        assert_eq!(frame.pressed(Point { x: 45, y: 40 }), Some(&2));
    }

    #[test]
    fn a_frame_draws_its_ground_then_what_is_on_it() {
        let frame = laid_out(Element::button("a", 1));

        assert_eq!(frame.scene().items().len(), 3);
    }
}
