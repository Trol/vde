use crate::{matrix::Matrix, stored::Range};

const LINES_OF_HD: i32 = 720;
const BITS_OF_A_LONG_SAMPLE: u32 = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Coefficients {
    Bt601,
    #[default]
    Bt709,
    Bt2020,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Chroma {
    #[default]
    Left,
    Middle,
    TopLeft,
    Top,
    BottomLeft,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Yuv {
    pub coefficients: Coefficients,
    pub chroma: Chroma,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntoRgb {
    pub lifted: [f64; 3],
    pub matrix: Matrix,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FromRgb {
    pub lifted: [f64; 3],
    pub matrix: Matrix,
}

#[derive(Clone, Copy)]
struct Codes {
    lifted: [f64; 3],
    spans: [f64; 3],
}

impl Coefficients {
    pub const fn usual_for(lines: i32) -> Self {
        if lines < LINES_OF_HD {
            Self::Bt601
        } else {
            Self::Bt709
        }
    }

    const fn red_and_blue(self) -> (f64, f64) {
        match self {
            Self::Bt601 => (0.299, 0.114),
            Self::Bt709 => (0.2126, 0.0722),
            Self::Bt2020 => (0.2627, 0.0593),
        }
    }

    pub const fn into_rgb(self) -> Matrix {
        let (red, blue) = self.red_and_blue();

        let green = 1.0 - red - blue;
        let (of_red, of_blue) = (2.0 * (1.0 - red), 2.0 * (1.0 - blue));

        Matrix([
            [1.0, 0.0, of_red],
            [1.0, -of_blue * blue / green, -of_red * red / green],
            [1.0, of_blue, 0.0],
        ])
    }

    pub const fn from_rgb(self) -> Matrix {
        let (red, blue) = self.red_and_blue();

        let green = 1.0 - red - blue;
        let (of_red, of_blue) = (2.0 * (1.0 - red), 2.0 * (1.0 - blue));

        Matrix([
            [red, green, blue],
            [-red / of_blue, -green / of_blue, 0.5],
            [0.5, -green / of_red, -blue / of_red],
        ])
    }
}

impl Chroma {
    pub const fn offset(self) -> [f64; 2] {
        match self {
            Self::Left => [0.0, 0.5],
            Self::Middle => [0.5, 0.5],
            Self::TopLeft => [0.0, 0.0],
            Self::Top => [0.5, 0.0],
            Self::BottomLeft => [0.0, 1.0],
            Self::Bottom => [0.5, 1.0],
        }
    }

    pub fn moved_in_its_plane(self) -> [f64; 2] {
        self.offset().map(|offset| (0.5 - offset) / 2.0)
    }
}

impl Yuv {
    pub fn into_rgb(self, range: Range, bits: u32) -> IntoRgb {
        let Codes { lifted, spans } = Codes::of(range, bits);

        IntoRgb {
            lifted,
            matrix: self.coefficients.into_rgb() * Matrix::diagonal(spans.map(f64::recip)),
        }
    }

    pub fn from_rgb(self, range: Range, bits: u32) -> FromRgb {
        let Codes { lifted, spans } = Codes::of(range, bits);

        FromRgb {
            lifted,
            matrix: Matrix::diagonal(spans) * self.coefficients.from_rgb(),
        }
    }
}

impl Codes {
    fn of(range: Range, bits: u32) -> Self {
        let steps = f64::from(1_u32 << bits.saturating_sub(8));
        let most = f64::from((1_u32 << bits) - 1);
        let unseen_bits = if bits > 8 {
            BITS_OF_A_LONG_SAMPLE - bits
        } else {
            0
        };
        let whole =
            f64::from((1_u32 << (bits + unseen_bits)) - 1) / f64::from(1_u32 << unseen_bits);

        let (black, white_from_black, colour) = match range {
            Range::Full => (0.0, most, most),
            Range::Limited => (16.0 * steps, 219.0 * steps, 224.0 * steps),
        };
        let grey = 128.0 * steps;

        Self {
            lifted: [black, grey, grey].map(|code| code / whole),
            spans: [white_from_black, colour, colour].map(|codes| codes / whole),
        }
    }
}

impl IntoRgb {
    pub fn applied_to(&self, [luma, blue, red]: [f64; 3]) -> [f64; 3] {
        let [black, no_blue, no_red] = self.lifted;

        self.matrix
            .applied_to([luma - black, blue - no_blue, red - no_red])
            .map(|channel| channel.clamp(0.0, 1.0))
    }
}

impl FromRgb {
    pub fn applied_to(&self, rgb: [f64; 3]) -> [f64; 3] {
        let [black, no_blue, no_red] = self.lifted;
        let [luma, blue, red] = self.matrix.applied_to(rgb);

        [luma + black, blue + no_blue, red + no_red]
    }
}

#[cfg(test)]
mod tests {
    use super::{Chroma, Coefficients, Yuv};
    use crate::Range;

    fn written(coefficients: Coefficients) -> Yuv {
        Yuv {
            coefficients,
            ..Yuv::default()
        }
    }

    fn sampled(codes: [u32; 3], bits: u32) -> [f64; 3] {
        codes.map(|code| match bits {
            8 => f64::from(code) / 255.0,
            _ => f64::from(code << (16 - bits)) / 65535.0,
        })
    }

    #[test]
    fn the_matrices_are_those_the_standards_print() {
        for (coefficients, red, green, blue) in [
            (Coefficients::Bt601, 1.402, [-0.344_136, -0.714_136], 1.772),
            (
                Coefficients::Bt709,
                1.5748,
                [-0.187_324, -0.468_124],
                1.8556,
            ),
            (
                Coefficients::Bt2020,
                1.4746,
                [-0.164_553, -0.571_353],
                1.8814,
            ),
        ] {
            let printed = [[1.0, 0.0, red], [1.0, green[0], green[1]], [1.0, blue, 0.0]];
            let found = coefficients.into_rgb().0;

            for (found, printed) in found.as_flattened().iter().zip(printed.as_flattened()) {
                assert!(
                    (found - printed).abs() < 1e-6,
                    "{coefficients:?}: {found} is not {printed}"
                );
            }
        }
    }

    #[test]
    fn the_codes_of_the_colour_bars_are_the_colours_of_the_bars() {
        const BARS: [[f64; 3]; 8] = [
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
        ];
        const BT601: [[u32; 3]; 8] = [
            [235, 128, 128],
            [210, 16, 146],
            [170, 166, 16],
            [145, 54, 34],
            [106, 202, 222],
            [81, 90, 240],
            [41, 240, 110],
            [16, 128, 128],
        ];
        const BT709: [[u32; 3]; 8] = [
            [235, 128, 128],
            [219, 16, 138],
            [188, 154, 16],
            [173, 42, 26],
            [78, 214, 230],
            [63, 102, 240],
            [32, 240, 118],
            [16, 128, 128],
        ];
        const BT2020: [[u32; 3]; 8] = [
            [940, 512, 512],
            [888, 64, 548],
            [710, 637, 64],
            [658, 189, 100],
            [346, 835, 924],
            [294, 387, 960],
            [116, 960, 476],
            [64, 512, 512],
        ];

        for (coefficients, bits, bars) in [
            (Coefficients::Bt601, 8, BT601),
            (Coefficients::Bt709, 8, BT709),
            (Coefficients::Bt2020, 10, BT2020),
        ] {
            let into_rgb = written(coefficients).into_rgb(Range::Limited, bits);
            let a_step = 2.0 / f64::from((1_u32 << bits) - 1);

            for (codes, wanted) in bars.into_iter().zip(BARS) {
                let found = into_rgb.applied_to(sampled(codes, bits));

                for (found, wanted) in found.into_iter().zip(wanted) {
                    assert!(
                        (found - wanted).abs() <= a_step,
                        "{coefficients:?} {codes:?}: {found} is not {wanted}"
                    );
                }
            }
        }
    }

    #[test]
    fn what_was_written_in_yuv_is_read_as_the_rgb_it_was_written_from() {
        const LEVELS: [f64; 4] = [0.0, 0.25, 0.7, 1.0];

        for coefficients in [
            Coefficients::Bt601,
            Coefficients::Bt709,
            Coefficients::Bt2020,
        ] {
            for (range, bits) in [
                (Range::Limited, 8),
                (Range::Full, 8),
                (Range::Limited, 10),
                (Range::Full, 10),
            ] {
                let (into_rgb, from_rgb) = (
                    written(coefficients).into_rgb(range, bits),
                    written(coefficients).from_rgb(range, bits),
                );

                for rgb in LEVELS.into_iter().flat_map(|red| {
                    LEVELS
                        .into_iter()
                        .flat_map(move |green| LEVELS.map(|blue| [red, green, blue]))
                }) {
                    let found = into_rgb.applied_to(from_rgb.applied_to(rgb));

                    for (found, wanted) in found.into_iter().zip(rgb) {
                        assert!(
                            (found - wanted).abs() < 1e-12,
                            "{coefficients:?} {range:?} {bits} {rgb:?}: {found} is not {wanted}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_full_range_goes_from_the_least_code_to_the_most_around_the_same_grey() {
        for (bits, most, grey) in [(8, 255, 128), (10, 1023, 512)] {
            let into_rgb = Yuv::default().into_rgb(Range::Full, bits);

            for (luma, wanted) in [
                (0, 0.0),
                (most, 1.0),
                (grey, f64::from(grey) / f64::from(most)),
            ] {
                for found in into_rgb.applied_to(sampled([luma, grey, grey], bits)) {
                    assert!((found - wanted).abs() < 1e-9, "{bits} {luma}: {found}");
                }
            }
        }
    }

    #[test]
    fn what_lies_past_black_and_white_is_cut_off() {
        let into_rgb = Yuv::default().into_rgb(Range::Limited, 8);

        for (codes, wanted) in [([4, 128, 128], [0.0; 3]), ([250, 128, 128], [1.0; 3])] {
            assert_eq!(into_rgb.applied_to(sampled(codes, 8)), wanted);
        }
    }

    #[test]
    fn a_sample_of_colour_is_found_in_the_middle_of_its_texel_from_where_it_was_taken() {
        for (chroma, offset) in [
            (Chroma::Left, [0.0, 0.5]),
            (Chroma::Middle, [0.5, 0.5]),
            (Chroma::TopLeft, [0.0, 0.0]),
            (Chroma::Top, [0.5, 0.0]),
            (Chroma::BottomLeft, [0.0, 1.0]),
            (Chroma::Bottom, [0.5, 1.0]),
        ] {
            assert_eq!(chroma.offset(), offset);

            for (offset, moved) in offset.into_iter().zip(chroma.moved_in_its_plane()) {
                for sample in [0.0, 1.0, 7.0] {
                    let taken_at = 2.0 * sample + 0.5 + offset;

                    assert_eq!(taken_at / 2.0 + moved, sample + 0.5, "{chroma:?}");
                }
            }
        }
    }

    #[test]
    fn pictures_of_few_lines_are_written_as_of_old() {
        for (lines, coefficients) in [
            (480, Coefficients::Bt601),
            (719, Coefficients::Bt601),
            (720, Coefficients::Bt709),
            (2160, Coefficients::Bt709),
        ] {
            assert_eq!(Coefficients::usual_for(lines), coefficients);
        }
    }
}
