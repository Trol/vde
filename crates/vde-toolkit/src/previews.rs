use vde_core::Picture;

use crate::element::{Element, Leaf, Menus};

pub(crate) const AROUND: f32 = 10.0;
pub(crate) const BETWEEN: f32 = 8.0;
pub(crate) const INSIDE: f32 = 6.0;
pub(crate) const HEAD: f32 = 28.0;
pub(crate) const ROW: f32 = 34.0;
pub(crate) const BETWEEN_ROWS: f32 = 2.0;
pub(crate) const AROUND_ROWS: f32 = 5.0;
const WIDE: f32 = 216.0;
const LEAST: f32 = 128.0;
const WIDE_ROWS: f32 = 300.0;
const FROM_THE_EDGE: f32 = 6.0;
const TALL_TO_WIDE: f32 = 0.625;

#[derive(Clone)]
pub struct Peek<M> {
    pub leaf: &'static str,
    pub chosen: M,
}

#[derive(Clone)]
pub struct Previews<M> {
    pub is_upright: bool,
    pub room: f32,
    pub windows: Vec<Preview<M>>,
}

#[derive(Clone)]
pub struct Preview<M> {
    pub window: String,
    pub title: String,
    pub picture: Option<Picture>,
    pub is_in_front: bool,
    pub is_put_away: bool,
    pub brought: M,
    pub closed: M,
    pub menu: Option<Menus<M>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spread {
    Cards { wide: f32 },
    Rows,
}

impl<M> Previews<M> {
    pub fn spread(&self) -> Spread {
        let count = self.windows.len().max(1) as f32;
        let room = self.room - 2.0 * (FROM_THE_EDGE + AROUND);

        let share = ((room - (count - 1.0) * BETWEEN) / count).floor();
        let wide = if self.is_upright {
            let picture = share - 2.0 * INSIDE - HEAD;

            (picture / TALL_TO_WIDE + 2.0 * INSIDE).floor()
        } else {
            share
        }
        .min(WIDE);

        if wide >= LEAST {
            Spread::Cards { wide }
        } else {
            Spread::Rows
        }
    }

    pub fn size(&self) -> (f32, f32) {
        let count = self.windows.len().max(1) as f32;

        match self.spread() {
            Spread::Cards { wide } => {
                let tall = tall_of_a_card(wide);
                let along = |one: f32| count * one + (count - 1.0) * BETWEEN + 2.0 * AROUND;

                if self.is_upright {
                    (wide + 2.0 * AROUND, along(tall))
                } else {
                    (along(wide), tall + 2.0 * AROUND)
                }
            }

            Spread::Rows => (
                WIDE_ROWS,
                count * ROW + (count - 1.0) * BETWEEN_ROWS + 2.0 * AROUND_ROWS,
            ),
        }
    }

    pub fn into_leaf(self) -> Leaf<M> {
        const TALLEST_ROWS: f32 = 480.0;

        let (wide, tall) = self.size();

        let tallest = match self.spread() {
            Spread::Cards { .. } => tall,
            Spread::Rows if self.is_upright => {
                tall.min(TALLEST_ROWS).min(self.room - 2.0 * FROM_THE_EDGE)
            }
            Spread::Rows => tall.min(TALLEST_ROWS),
        };

        Leaf {
            view: Element::Previews(Box::new(self)),
            wide,
            tallest,
        }
    }
}

pub(crate) fn tall_of_a_picture(wide: f32) -> f32 {
    ((wide - 2.0 * INSIDE) * TALL_TO_WIDE).round()
}

fn tall_of_a_card(wide: f32) -> f32 {
    INSIDE + HEAD + tall_of_a_picture(wide) + INSIDE
}

#[cfg(test)]
mod tests {
    use super::{Preview, Previews, Spread};

    fn previews(count: usize, is_upright: bool, room: f32) -> Previews<()> {
        let window = Preview {
            window: String::new(),
            title: String::new(),
            picture: None,
            is_in_front: false,
            is_put_away: false,
            brought: (),
            closed: (),
            menu: None,
        };

        Previews {
            is_upright,
            room,
            windows: vec![window; count],
        }
    }

    #[test]
    fn cards_get_smaller_as_they_no_longer_fit_and_become_rows_past_the_least_size() {
        assert_eq!(
            previews(1, false, 1920.0).spread(),
            Spread::Cards { wide: 216.0 }
        );
        assert_eq!(
            previews(8, false, 1920.0).spread(),
            Spread::Cards { wide: 216.0 }
        );
        assert_eq!(
            previews(10, false, 1920.0).spread(),
            Spread::Cards { wide: 181.0 }
        );
        assert_eq!(
            previews(13, false, 1920.0).spread(),
            Spread::Cards { wide: 137.0 }
        );
        assert_eq!(previews(15, false, 1920.0).spread(), Spread::Rows);
    }

    #[test]
    fn cards_below_one_another_get_smaller_to_fit_the_height_of_the_screen() {
        assert_eq!(
            previews(3, true, 1080.0).spread(),
            Spread::Cards { wide: 216.0 }
        );
        assert_eq!(
            previews(8, true, 1080.0).spread(),
            Spread::Cards { wide: 146.0 }
        );
        assert_eq!(previews(9, true, 1080.0).spread(), Spread::Rows);
    }

    #[test]
    fn the_leaf_is_as_large_as_its_cards_with_no_picture_cut_off() {
        let three = previews(3, false, 1920.0).into_leaf();
        let many = previews(40, false, 1920.0).into_leaf();

        assert_eq!((three.wide, three.tallest), (684.0, 188.0));
        assert_eq!((many.wide, many.tallest), (300.0, 480.0));
    }
}
