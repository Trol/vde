#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turn {
    #[default]
    Upright,
    Quarter,
    Half,
    ThreeQuarters,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turned {
    pub is_mirrored: bool,
    pub turn: Turn,
}

impl Turned {
    pub const fn lies_on_its_side(self) -> bool {
        matches!(self.turn, Turn::Quarter | Turn::ThreeQuarters)
    }

    fn found(self, [across, down]: [f64; 2]) -> [f64; 2] {
        let across = if self.is_mirrored {
            1.0 - across
        } else {
            across
        };

        match self.turn {
            Turn::Upright => [across, down],
            Turn::Quarter => [down, 1.0 - across],
            Turn::Half => [1.0 - across, 1.0 - down],
            Turn::ThreeQuarters => [1.0 - down, across],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub origin: [f32; 2],
    pub across: [f32; 2],
    pub down: [f32; 2],
}

impl Seen {
    pub const WHOLE: Self = Self {
        origin: [0.0, 0.0],
        across: [1.0, 0.0],
        down: [0.0, 1.0],
    };

    pub fn part(turned: Turned, [x, y, width, height]: [f64; 4]) -> Self {
        let origin = turned.found([x, y]);
        let from_the_origin = |place| {
            let [across, down] = turned.found(place);

            [(across - origin[0]) as f32, (down - origin[1]) as f32]
        };

        Self {
            origin: origin.map(|value| value as f32),
            across: from_the_origin([x + width, y]),
            down: from_the_origin([x, y + height]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Seen, Turn, Turned};

    const ALL: [f64; 4] = [0.0, 0.0, 1.0, 1.0];

    fn corners(turned: Turned) -> [[f32; 2]; 2] {
        let Seen { origin, across, .. } = Seen::part(turned, ALL);

        [origin, [origin[0] + across[0], origin[1] + across[1]]]
    }

    #[test]
    fn a_picture_turned_against_the_clock_has_its_right_corner_at_the_left() {
        let turned = |turn| Turned {
            is_mirrored: false,
            turn,
        };

        assert_eq!(corners(turned(Turn::Upright)), [[0.0, 0.0], [1.0, 0.0]]);
        assert_eq!(corners(turned(Turn::Quarter)), [[0.0, 1.0], [0.0, 0.0]]);
        assert_eq!(corners(turned(Turn::Half)), [[1.0, 1.0], [0.0, 1.0]]);
        assert_eq!(
            corners(turned(Turn::ThreeQuarters)),
            [[1.0, 0.0], [1.0, 1.0]]
        );
    }

    #[test]
    fn a_picture_is_mirrored_before_it_is_turned() {
        let turned = |turn| Turned {
            is_mirrored: true,
            turn,
        };

        assert_eq!(corners(turned(Turn::Upright)), [[1.0, 0.0], [0.0, 0.0]]);
        assert_eq!(corners(turned(Turn::Quarter)), [[0.0, 0.0], [0.0, 1.0]]);
        assert_eq!(corners(turned(Turn::Half)), [[0.0, 1.0], [1.0, 1.0]]);
        assert_eq!(
            corners(turned(Turn::ThreeQuarters)),
            [[1.0, 1.0], [1.0, 0.0]]
        );
    }

    #[test]
    fn a_part_is_a_part_of_the_picture_as_it_is_seen() {
        let on_its_side = Turned {
            is_mirrored: false,
            turn: Turn::Quarter,
        };

        assert_eq!(Seen::part(Turned::default(), ALL), Seen::WHOLE);
        assert_eq!(
            Seen::part(on_its_side, [0.5, 0.0, 0.25, 1.0]),
            Seen {
                origin: [0.0, 0.5],
                across: [0.0, -0.25],
                down: [1.0, 0.0],
            }
        );
    }
}
