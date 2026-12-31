use crate::matrix::Matrix;

const BRADFORD: Matrix = Matrix([
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
]);
const D65: Chromaticity = Chromaticity {
    x: 0.3127,
    y: 0.3290,
};
pub(crate) const UNTINTED_KELVIN: f64 = 6500.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chromaticity {
    pub x: f64,
    pub y: f64,
}

impl Chromaticity {
    fn is_a_colour(self) -> bool {
        self.x >= 0.0 && self.y > 0.0 && self.x + self.y <= 1.0
    }

    fn at_full_light(self) -> [f64; 3] {
        [self.x / self.y, 1.0, (1.0 - self.x - self.y) / self.y]
    }

    pub fn daylight(kelvin: f64) -> Self {
        let inverse = 1000.0 / kelvin.clamp(4000.0, 25_000.0);
        let [a, b, c, d] = if kelvin <= 7000.0 {
            [-4.607_0, 2.967_8, 0.099_11, 0.244_063]
        } else {
            [-2.006_4, 1.901_8, 0.247_48, 0.237_040]
        };

        let x = ((a * inverse + b) * inverse + c) * inverse + d;

        Self {
            x,
            y: (-3.0 * x + 2.87) * x - 0.275,
        }
    }

    fn warmed(self, kelvin: f64) -> Self {
        let from = of_a_black_body(UNTINTED_KELVIN);
        let to = of_a_black_body(kelvin.min(UNTINTED_KELVIN));

        Self {
            x: self.x + to.x - from.x,
            y: self.y + to.y - from.y,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Primaries {
    pub red: Chromaticity,
    pub green: Chromaticity,
    pub blue: Chromaticity,
    pub white: Chromaticity,
}

impl Primaries {
    pub const BT709: Self = Self {
        red: Chromaticity { x: 0.640, y: 0.330 },
        green: Chromaticity { x: 0.300, y: 0.600 },
        blue: Chromaticity { x: 0.150, y: 0.060 },
        white: D65,
    };
    pub const DISPLAY_P3: Self = Self {
        red: Chromaticity { x: 0.680, y: 0.320 },
        green: Chromaticity { x: 0.265, y: 0.690 },
        blue: Chromaticity { x: 0.150, y: 0.060 },
        white: D65,
    };
    pub const BT2020: Self = Self {
        red: Chromaticity { x: 0.708, y: 0.292 },
        green: Chromaticity { x: 0.170, y: 0.797 },
        blue: Chromaticity { x: 0.131, y: 0.046 },
        white: D65,
    };
    pub const PAL: Self = Self {
        red: Chromaticity { x: 0.640, y: 0.330 },
        green: Chromaticity { x: 0.290, y: 0.600 },
        blue: Chromaticity { x: 0.150, y: 0.060 },
        white: D65,
    };
    pub const NTSC: Self = Self {
        red: Chromaticity { x: 0.630, y: 0.340 },
        green: Chromaticity { x: 0.310, y: 0.595 },
        blue: Chromaticity { x: 0.155, y: 0.070 },
        white: D65,
    };
    pub const DCI_P3: Self = Self {
        white: Chromaticity { x: 0.314, y: 0.351 },
        ..Self::DISPLAY_P3
    };
    pub const ADOBE_RGB: Self = Self {
        red: Chromaticity { x: 0.640, y: 0.330 },
        green: Chromaticity { x: 0.210, y: 0.710 },
        blue: Chromaticity { x: 0.150, y: 0.060 },
        white: D65,
    };
    pub const WORKING: Self = Self::BT2020;

    pub fn are_plausible(&self) -> bool {
        const LEAST_AREA: f64 = 0.05;

        let corners = [self.red, self.green, self.blue, self.white];

        corners.into_iter().all(Chromaticity::is_a_colour)
            && turn(self.red, self.green, self.blue) / 2.0 >= LEAST_AREA
            && self.holds(self.white)
    }

    pub fn are_near(&self, other: &Self) -> bool {
        const STEP_OF_AN_EDID: f64 = 1.0 / 1024.0;

        [
            (self.red, other.red),
            (self.green, other.green),
            (self.blue, other.blue),
            (self.white, other.white),
        ]
        .into_iter()
        .all(|(ours, theirs)| {
            (ours.x - theirs.x).abs() < STEP_OF_AN_EDID
                && (ours.y - theirs.y).abs() < STEP_OF_AN_EDID
        })
    }

    pub fn holds(&self, colour: Chromaticity) -> bool {
        turn(self.red, self.green, colour) > 0.0
            && turn(self.green, self.blue, colour) > 0.0
            && turn(self.blue, self.red, colour) > 0.0
    }

    pub fn warming(&self, kelvin: f64) -> Option<Matrix> {
        let to_xyz = self.to_xyz()?;

        Some(to_xyz.inverse()? * adaptation(self.white, self.white.warmed(kelvin))? * to_xyz)
    }

    pub fn conversion_to(&self, other: &Self) -> Option<Matrix> {
        self.conversion_adapted_to(other, other.white)
    }

    pub(crate) fn conversion_adapted_to(
        &self,
        other: &Self,
        white: Chromaticity,
    ) -> Option<Matrix> {
        let adapted = adaptation(self.white, white)?;

        Some(other.to_xyz()?.inverse()? * adapted * self.to_xyz()?)
    }

    fn to_xyz(self) -> Option<Matrix> {
        let [red, green, blue] = [self.red, self.green, self.blue].map(Chromaticity::at_full_light);

        let columns = Matrix([0, 1, 2].map(|row| [red[row], green[row], blue[row]]));
        let light_of_each = columns.inverse()?.applied_to(self.white.at_full_light());

        Some(columns * Matrix::diagonal(light_of_each))
    }
}

fn adaptation(from: Chromaticity, to: Chromaticity) -> Option<Matrix> {
    bradford_adaptation(from.at_full_light(), to.at_full_light())
}

pub(crate) fn bradford_adaptation(from: [f64; 3], to: [f64; 3]) -> Option<Matrix> {
    let from = BRADFORD.applied_to(from);
    let to = BRADFORD.applied_to(to);

    if from.into_iter().any(|cone| !cone.is_normal()) {
        return None;
    }

    let gains = [0, 1, 2].map(|cone| to[cone] / from[cone]);

    if gains.into_iter().any(|gain| !gain.is_finite()) {
        return None;
    }

    Some(BRADFORD.inverse()? * Matrix::diagonal(gains) * BRADFORD)
}

fn of_a_black_body(kelvin: f64) -> Chromaticity {
    let inverse = 1000.0 / kelvin.clamp(1667.0, 25_000.0);
    let cubic = |[a, b, c, d]: [f64; 4], at: f64| ((a * at + b) * at + c) * at + d;

    let x = if kelvin <= 4000.0 {
        cubic(
            [-0.266_123_9, -0.234_358_9, 0.877_695_6, 0.179_910],
            inverse,
        )
    } else {
        cubic([-3.025_846_9, 2.107_037_9, 0.222_634_7, 0.240_390], inverse)
    };
    let y = if kelvin <= 2222.0 {
        cubic([-1.106_381_4, -1.348_110_2, 2.185_558_32, -0.202_196_83], x)
    } else if kelvin <= 4000.0 {
        cubic(
            [-0.954_947_6, -1.374_185_93, 2.091_370_15, -0.167_488_67],
            x,
        )
    } else {
        cubic([3.081_758_0, -5.873_386_70, 3.751_129_97, -0.370_014_83], x)
    };

    Chromaticity { x, y }
}

fn turn(first: Chromaticity, second: Chromaticity, third: Chromaticity) -> f64 {
    (second.x - first.x) * (third.y - first.y) - (second.y - first.y) * (third.x - first.x)
}

#[cfg(test)]
mod tests {
    use super::{Chromaticity, Primaries};

    fn assert_near(found: [f64; 3], wanted: [f64; 3], by: f64) {
        for (found, wanted) in found.into_iter().zip(wanted) {
            assert!((found - wanted).abs() < by, "{found} is not {wanted}");
        }
    }

    #[test]
    fn bt709_red_lands_in_bt2020_where_the_standard_puts_it() {
        let conversion = Primaries::BT709.conversion_to(&Primaries::BT2020).unwrap();

        assert_near(
            conversion.applied_to([1.0, 0.0, 0.0]),
            [0.6274, 0.0691, 0.0164],
            1e-4,
        );
    }

    #[test]
    fn white_stays_white_on_a_panel_whose_white_is_another() {
        let warm = Primaries {
            white: Chromaticity { x: 0.33, y: 0.34 },
            ..Primaries::DISPLAY_P3
        };

        let conversion = Primaries::WORKING.conversion_to(&warm).unwrap();

        assert_near(conversion.applied_to([1.0; 3]), [1.0; 3], 1e-9);
    }

    #[test]
    fn the_daylight_of_6504_kelvin_is_d65() {
        let daylight = Chromaticity::daylight(6504.0);

        assert!((daylight.x - 0.3127).abs() < 2e-4, "{daylight:?}");
        assert!((daylight.y - 0.3290).abs() < 2e-4, "{daylight:?}");
    }

    #[test]
    fn daylight_grows_bluer_the_hotter_it_is_and_has_no_step_at_7000_kelvin() {
        let [warm, below, above, cool] =
            [4000.0, 7000.0, 7000.1, 10_000.0].map(Chromaticity::daylight);

        assert!(warm.x > below.x && below.x > cool.x);
        assert!(warm.y > below.y && below.y > cool.y);
        assert!((below.x - above.x).abs() < 2e-4 && (below.y - above.y).abs() < 2e-4);
        assert!((warm.x - 0.3823).abs() < 1e-3, "{warm:?}");
        assert!((cool.x - 0.2788).abs() < 1e-3, "{cool:?}");
    }

    #[test]
    fn primaries_no_panel_could_have_are_told_apart() {
        let flat = Primaries {
            green: Primaries::BT709.red,
            ..Primaries::BT709
        };
        let swapped = Primaries {
            red: Primaries::BT709.blue,
            blue: Primaries::BT709.red,
            ..Primaries::BT709
        };
        let nowhere = Primaries {
            white: Chromaticity { x: 0.0, y: 0.0 },
            ..Primaries::BT709
        };

        for sound in [Primaries::BT709, Primaries::DISPLAY_P3, Primaries::BT2020] {
            assert!(sound.are_plausible());
        }

        for broken in [flat, swapped, nowhere] {
            assert!(!broken.are_plausible());
        }
    }
}
