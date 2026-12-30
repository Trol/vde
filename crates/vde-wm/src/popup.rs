use vde_core::{Point, Rect, Size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Toward {
    Start,
    #[default]
    Middle,
    End,
}

impl Toward {
    const fn flipped(self) -> Self {
        match self {
            Self::Start => Self::End,
            Self::Middle => Self::Middle,
            Self::End => Self::Start,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Along {
    pub length: i32,
    pub beside: i32,
    pub beside_length: i32,
    pub offset: i32,
    pub anchor: Toward,
    pub gravity: Toward,
    pub flips: bool,
    pub slides: bool,
    pub shrinks: bool,
}

impl Along {
    fn start(&self, anchor: Toward, gravity: Toward) -> i64 {
        let length = i64::from(self.length);
        let beside_length = i64::from(self.beside_length);
        let anchored = match anchor {
            Toward::Start => 0,
            Toward::Middle => beside_length / 2,
            Toward::End => beside_length,
        };
        let back = match gravity {
            Toward::Start => length,
            Toward::Middle => length / 2,
            Toward::End => 0,
        };

        i64::from(self.beside) + i64::from(self.offset) + anchored - back
    }

    fn placed(&self, first: i64, last: i64) -> (i32, i32) {
        let mut length = i64::from(self.length);
        let fits = |start: i64, length: i64| start >= first && start + length <= last;
        let mut start = self.start(self.anchor, self.gravity);

        if self.flips && !fits(start, length) {
            let flipped = self.start(self.anchor.flipped(), self.gravity.flipped());

            if fits(flipped, length) {
                start = flipped;
            }
        }

        if self.slides && !fits(start, length) {
            start = if self.gravity == Toward::Start {
                start.max(first).min(last - length)
            } else {
                start.min(last - length).max(first)
            };
        }

        if self.shrinks && !fits(start, length) {
            let kept = start.max(first);
            let left = (start + length).min(last) - kept;

            if left > 0 {
                (start, length) = (kept, left);
            }
        }

        (narrowed(start), narrowed(length))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub across: Along,
    pub down: Along,
    pub is_reactive: bool,
}

impl Rules {
    pub const fn are_whole(&self) -> bool {
        self.across.length > 0
            && self.down.length > 0
            && self.across.beside_length > 0
            && self.down.beside_length > 0
    }

    pub const fn beside(&self) -> Rect {
        Rect::new(
            self.across.beside,
            self.down.beside,
            self.across.beside_length,
            self.down.beside_length,
        )
    }

    pub fn area(&self, parent: Point, free: Rect) -> Rect {
        let within = |along: &Along, parent: i32, first: i32, last: i32| {
            let parent = i64::from(parent);

            along.placed(i64::from(first) - parent, i64::from(last) - parent)
        };
        let (x, width) = within(&self.across, parent.x, free.origin.x, free.right());
        let (y, height) = within(&self.down, parent.y, free.origin.y, free.bottom());

        Rect {
            origin: Point { x, y },
            size: Size { width, height },
        }
    }
}

fn narrowed(value: i64) -> i32 {
    value.clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

#[cfg(test)]
mod tests {
    use vde_core::{Point, Rect};

    use super::{Along, Rules, Toward};

    const SCREEN: Rect = Rect::new(0, 0, 1000, 800);

    fn menu_below_a_button() -> Rules {
        Rules {
            across: Along {
                length: 200,
                beside: 10,
                beside_length: 50,
                anchor: Toward::Start,
                gravity: Toward::End,
                ..Along::default()
            },
            down: Along {
                length: 300,
                beside: 5,
                beside_length: 20,
                anchor: Toward::End,
                gravity: Toward::End,
                ..Along::default()
            },
            is_reactive: false,
        }
    }

    #[test]
    fn a_menu_opens_below_its_button_where_there_is_room() {
        let area = menu_below_a_button().area(Point { x: 100, y: 100 }, SCREEN);

        assert_eq!(area, Rect::new(10, 25, 200, 300));
    }

    #[test]
    fn a_popup_without_a_side_is_in_the_middle_and_moved_by_its_offset() {
        let along = Along {
            length: 20,
            beside: 100,
            beside_length: 50,
            offset: 3,
            ..Along::default()
        };
        let rules = Rules {
            across: along,
            down: along,
            is_reactive: false,
        };

        assert_eq!(
            rules.area(Point::default(), SCREEN),
            Rect::new(118, 118, 20, 20)
        );
    }

    #[test]
    fn a_menu_without_room_below_opens_above_and_only_if_it_fits_there() {
        let mut rules = menu_below_a_button();
        let low = Point { x: 100, y: 700 };

        let as_asked = rules.area(low, SCREEN);

        rules.down.flips = true;

        assert_eq!(rules.area(low, SCREEN).origin.y, 5 - 300);

        rules.down.length = 750;

        assert_eq!(rules.area(low, SCREEN).origin.y, as_asked.origin.y);
    }

    #[test]
    fn a_menu_slides_back_onto_the_screen() {
        let mut rules = menu_below_a_button();

        rules.across.slides = true;

        assert_eq!(
            rules.area(Point { x: 900, y: 0 }, SCREEN).origin.x + 900,
            800
        );

        rules.across.length = 1200;

        assert_eq!(rules.area(Point { x: 900, y: 0 }, SCREEN).origin.x + 900, 0);
    }

    #[test]
    fn a_menu_larger_than_the_screen_is_cut_to_it() {
        let mut rules = menu_below_a_button();

        rules.down.length = 2000;
        rules.down.slides = true;
        rules.down.shrinks = true;

        let area = rules.area(Point { x: 0, y: 100 }, SCREEN);

        assert_eq!((area.origin.y, area.size.height), (-100, 800));
    }

    #[test]
    fn numbers_beyond_all_measure_are_no_overflow() {
        let along = Along {
            length: i32::MAX,
            beside: i32::MAX,
            beside_length: i32::MAX,
            offset: i32::MAX,
            anchor: Toward::End,
            gravity: Toward::End,
            ..Along::default()
        };
        let rules = Rules {
            across: along,
            down: along,
            is_reactive: false,
        };

        assert_eq!(rules.area(Point::default(), SCREEN).origin.x, i32::MAX);
    }
}
