use vde_core::{Picture, Size};

use crate::element::{Element, Leaf, Menus};

pub(crate) const AROUND: f32 = 10.0;
pub(crate) const BETWEEN: f32 = 8.0;
pub(crate) const INSIDE: f32 = 8.0;
pub(crate) const HEAD: f32 = 16.0;
pub(crate) const ROW: f32 = 34.0;
pub(crate) const BETWEEN_ROWS: f32 = 2.0;
pub(crate) const AROUND_ROWS: f32 = 5.0;
const WIDE: f32 = 204.0;
const TALL: f32 = 128.0;
const LEAST_SHARE: f32 = 0.56;
const WIDE_ROWS: f32 = 300.0;
const FROM_THE_EDGE: f32 = 6.0;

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
    pub size: Size,
    pub picture: Option<Picture>,
    pub is_in_front: bool,
    pub is_put_away: bool,
    pub brought: M,
    pub closed: M,
    pub menu: Option<Menus<M>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spread {
    Cards { share: f32 },
    Rows,
}

impl<M> Preview<M> {
    fn fits(&self, share: f32, is_upright: bool) -> (f32, f32) {
        const SHAPES: (f32, f32) = (0.9, 1.9);

        let (width, height) = if self.size.width <= 0 || self.size.height <= 0 {
            (WIDE, TALL)
        } else {
            (self.size.width as f32, self.size.height as f32)
        };

        let shape = (width / height).clamp(SHAPES.0, SHAPES.1);

        if is_upright {
            let wide = WIDE * share;

            (wide, (wide / shape).min(wide))
        } else {
            let tall = TALL * share;

            ((tall * shape).min(width).max(tall * SHAPES.0), tall)
        }
    }
}

impl<M> Previews<M> {
    pub fn spread(&self) -> Spread {
        let count = self.windows.len().max(1) as f32;
        let beside = if self.is_upright {
            HEAD + 3.0 * INSIDE
        } else {
            2.0 * INSIDE
        };
        let room = self.room - 2.0 * (FROM_THE_EDGE + AROUND);
        let pictures: f32 = self
            .windows
            .iter()
            .map(|window| window.fits(1.0, self.is_upright))
            .map(|(wide, tall)| if self.is_upright { tall } else { wide })
            .sum();

        let share = (room - count * beside - (count - 1.0) * BETWEEN) / pictures.max(1.0);

        if share >= LEAST_SHARE {
            Spread::Cards {
                share: share.min(1.0),
            }
        } else {
            Spread::Rows
        }
    }

    pub(crate) fn pictures(&self, share: f32) -> impl Iterator<Item = (f32, f32)> {
        self.windows
            .iter()
            .map(move |window| window.fits(share, self.is_upright))
            .map(|(wide, tall)| (wide.floor(), tall.floor()))
    }

    pub fn size(&self) -> (f32, f32) {
        let count = self.windows.len().max(1) as f32;

        match self.spread() {
            Spread::Cards { share } => {
                let between = (count - 1.0) * BETWEEN + 2.0 * AROUND;
                let cards = || self.pictures(share).map(card_around);

                if self.is_upright {
                    (
                        cards().map(|(wide, _)| wide).fold(0.0, f32::max) + 2.0 * AROUND,
                        cards().map(|(_, tall)| tall).sum::<f32>() + between,
                    )
                } else {
                    (
                        cards().map(|(wide, _)| wide).sum::<f32>() + between,
                        cards().map(|(_, tall)| tall).fold(0.0, f32::max) + 2.0 * AROUND,
                    )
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

pub(crate) fn card_around((wide, tall): (f32, f32)) -> (f32, f32) {
    (wide + 2.0 * INSIDE, HEAD + tall + 3.0 * INSIDE)
}

#[cfg(test)]
mod tests {
    use vde_core::Size;

    use super::{INSIDE, Preview, Previews, Spread, card_around};

    const A_SCREEN: Size = Size {
        width: 1920,
        height: 1080,
    };

    fn of_windows(sizes: &[Size], is_upright: bool, room: f32) -> Previews<()> {
        let window = |size| Preview {
            window: String::new(),
            title: String::new(),
            size,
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
            windows: sizes.iter().copied().map(window).collect(),
        }
    }

    fn previews(count: usize, is_upright: bool, room: f32) -> Previews<()> {
        of_windows(&vec![A_SCREEN; count], is_upright, room)
    }

    #[test]
    fn a_card_is_as_wide_as_the_picture_of_its_window() {
        for (width, height, wide) in [
            (1920, 1080, 227.0),
            (1000, 1000, 128.0),
            (800, 600, 170.0),
            (180, 100, 180.0),
            (400, 900, 115.0),
            (3000, 500, 243.0),
        ] {
            let window = of_windows(&[Size { width, height }], false, 1920.0);
            let picture = window.pictures(1.0).next().unwrap();

            assert_eq!(picture, (wide, 128.0), "{width} × {height}");
            assert_eq!(card_around(picture).0, wide + 2.0 * INSIDE);
        }
    }

    #[test]
    fn cards_below_one_another_are_all_as_wide_and_as_tall_as_their_windows_are() {
        let sizes =
            [(1920, 1080), (800, 600), (400, 900)].map(|(width, height)| Size { width, height });
        let previews = of_windows(&sizes, true, 1080.0);

        assert_eq!(
            previews.pictures(1.0).collect::<Vec<_>>(),
            [(204.0, 114.0), (204.0, 153.0), (204.0, 204.0)]
        );
    }

    #[test]
    fn cards_get_smaller_as_they_no_longer_fit_and_become_rows_past_the_least_size() {
        for (is_upright, room) in [(false, 1920.0), (true, 1080.0)] {
            let mut before = 1.0;
            let mut count = 1;

            while let Spread::Cards { share } = previews(count, is_upright, room).spread() {
                let (wide, tall) = previews(count, is_upright, room).size();

                assert!(share <= before);
                assert!(if is_upright { tall } else { wide } <= room - 12.0);

                before = share;
                count += 1;
            }

            assert!(before < 0.7 && count > 6, "{count} {before}");
        }
    }

    #[test]
    fn the_leaf_is_as_large_as_its_cards_with_no_picture_cut_off() {
        let three = previews(3, false, 1920.0).into_leaf();
        let many = previews(40, false, 1920.0).into_leaf();

        assert_eq!((three.wide, three.tallest), (765.0, 188.0));
        assert_eq!((many.wide, many.tallest), (300.0, 480.0));
    }
}
