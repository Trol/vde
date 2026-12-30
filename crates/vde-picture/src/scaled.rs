use std::{collections::VecDeque, sync::LazyLock};

use vde_core::{Pixels, Size};

const STEPS: usize = 4096;

static INTO_LIGHT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|value| {
        let value = value as f32 / 255.0;

        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    })
});
static FROM_LIGHT: LazyLock<Vec<u8>> = LazyLock::new(|| {
    (0..=STEPS)
        .map(|step| {
            let light = step as f32 / STEPS as f32;
            let value = if light <= 0.003_130_8 {
                light * 12.92
            } else {
                1.055 * light.powf(1.0 / 2.4) - 0.055
            };

            (value * 255.0).round() as u8
        })
        .collect()
});

type Light = [f32; 4];

struct Share {
    first: usize,
    weights: Vec<f32>,
}

pub fn scaled(pixels: &Pixels, to: Size) -> Pixels {
    if to == pixels.size {
        return pixels.clone();
    }

    of_a_part(
        pixels,
        (0.0, 0.0),
        (f64::from(pixels.size.width), f64::from(pixels.size.height)),
        to,
    )
}

pub fn covering(pixels: &Pixels, to: Size) -> Pixels {
    let (width, height) = (f64::from(pixels.size.width), f64::from(pixels.size.height));

    let scale = (f64::from(to.width) / width).max(f64::from(to.height) / height);
    let seen = (f64::from(to.width) / scale, f64::from(to.height) / scale);
    let from = ((width - seen.0) / 2.0, (height - seen.1) / 2.0);

    of_a_part(pixels, from, seen, to)
}

fn of_a_part(pixels: &Pixels, from: (f64, f64), seen: (f64, f64), to: Size) -> Pixels {
    let across = shares(from.0, seen.0, pixels.size.width, to.width);
    let down = shares(from.1, seen.1, pixels.size.height, to.height);

    let mut made = Pixels::clear(to);
    let row_of_one = pixels.size.width as usize * Pixels::BYTES_OF_ONE;
    let row_of_the_other = to.width as usize * Pixels::BYTES_OF_ONE;

    if row_of_one == 0 || row_of_the_other == 0 {
        return made;
    }

    let mut rows: VecDeque<Vec<Light>> = VecDeque::new();
    let mut first = 0;

    for (share, made) in down
        .iter()
        .zip(made.bytes.chunks_exact_mut(row_of_the_other))
    {
        while first < share.first && !rows.is_empty() {
            rows.pop_front();
            first += 1;
        }

        if rows.is_empty() {
            first = share.first;
        }

        while rows.len() < share.weights.len() {
            let row = &pixels.bytes[(first + rows.len()) * row_of_one..][..row_of_one];

            rows.push_back(narrowed(row, &across));
        }

        for (at, pixel) in made.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let mut light = Light::default();

            for (row, weight) in rows.iter().zip(&share.weights) {
                for (sum, part) in light.iter_mut().zip(row[at]) {
                    *sum += part * weight;
                }
            }

            *pixel = shown(light);
        }
    }

    made
}

fn shares(from: f64, seen: f64, length: i32, to: i32) -> Vec<Share> {
    let step = seen / f64::from(to.max(1));
    let reach = step.max(1.0);
    let last = f64::from(length - 1);

    (0..to)
        .map(|place| {
            let middle = from + (f64::from(place) + 0.5) * step - 0.5;
            let first = (middle - reach).ceil().clamp(0.0, last);

            let end = (middle + reach).floor().clamp(first, last);

            let mut weights: Vec<f32> = (first as usize..=end as usize)
                .map(|at| (1.0 - (at as f64 - middle).abs() / reach).max(0.0) as f32)
                .collect();

            let whole: f32 = weights.iter().sum();

            if whole > 0.0 {
                weights.iter_mut().for_each(|weight| *weight /= whole);
            } else {
                let share = 1.0 / weights.len() as f32;

                weights.fill(share);
            }

            Share {
                first: first as usize,
                weights,
            }
        })
        .collect()
}

fn narrowed(row: &[u8], across: &[Share]) -> Vec<Light> {
    let row: Vec<Light> = row.as_chunks().0.iter().map(lit).collect();

    across
        .iter()
        .map(|share| {
            let mut light = Light::default();

            for (pixel, weight) in row[share.first..].iter().zip(&share.weights) {
                for (sum, part) in light.iter_mut().zip(pixel) {
                    *sum += part * weight;
                }
            }

            light
        })
        .collect()
}

fn lit(pixel: &[u8; 4]) -> Light {
    let [blue, green, red, alpha] = *pixel;

    if alpha == 0 {
        return Light::default();
    }

    let share = f32::from(alpha) / 255.0;
    let light = |part: u8| {
        let whole = if alpha == u8::MAX {
            part
        } else {
            (u32::from(part) * 255 / u32::from(alpha)).min(255) as u8
        };

        INTO_LIGHT[usize::from(whole)] * share
    };

    [light(blue), light(green), light(red), share]
}

fn shown([blue, green, red, alpha]: Light) -> [u8; 4] {
    if alpha <= 0.0 {
        return [0; 4];
    }

    let value = |light: f32| {
        let step = (light / alpha).clamp(0.0, 1.0) * STEPS as f32;

        (f32::from(FROM_LIGHT[step.round() as usize]) * alpha).round() as u8
    };

    [
        value(blue),
        value(green),
        value(red),
        (alpha * 255.0).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use vde_core::{Pixels, Size};

    use super::{covering, scaled};

    const WHITE: [u8; 4] = [255; 4];
    const BLACK: [u8; 4] = [0, 0, 0, 255];

    fn size(width: i32, height: i32) -> Size {
        Size { width, height }
    }

    fn pixels(width: i32, all: &[[u8; 4]]) -> Pixels {
        Pixels {
            size: size(width, all.len() as i32 / width),
            bytes: all.concat(),
        }
    }

    #[test]
    fn colours_are_mixed_as_light_and_not_as_numbers() {
        let checked: Vec<[u8; 4]> = (0..64)
            .map(|at| if (at + at / 8) % 2 == 0 { WHITE } else { BLACK })
            .collect();
        let small = scaled(&pixels(8, &checked), size(2, 2));

        for pixel in small.bytes.chunks(4) {
            assert!(pixel[0].abs_diff(188) <= 3, "{pixel:?}");
            assert_eq!(pixel[3], 255);
        }
    }

    #[test]
    fn one_colour_stays_the_same_at_every_size() {
        let same = pixels(5, &[[10, 90, 200, 255]; 15]);

        for to in [size(1, 1), size(3, 7), size(5, 3), size(40, 2)] {
            let made = scaled(&same, to);

            assert_eq!(made.size, to);
            assert!(
                made.bytes.chunks(4).all(|pixel| pixel
                    .iter()
                    .zip([10, 90, 200, 255])
                    .all(|(a, b)| a.abs_diff(b) <= 1)),
                "{to:?}"
            );
        }
    }

    #[test]
    fn a_picture_that_covers_loses_its_sides_and_keeps_its_middle() {
        let wide = pixels(4, &[BLACK, WHITE, WHITE, BLACK]);
        let made = covering(&wide, size(2, 1));
        let square = covering(&wide, size(1, 1));

        assert_eq!(made.size, size(2, 1));
        assert!(square.bytes[0] > 250, "{:?}", square.bytes);
    }

    #[test]
    fn what_is_clear_adds_no_colour_to_what_is_beside_it() {
        let half = pixels(2, &[[0, 0, 255, 255], [0, 0, 0, 0]]);
        let made = scaled(&half, size(1, 1));

        assert_eq!(made.bytes, [0, 0, 128, 128]);
    }
}
