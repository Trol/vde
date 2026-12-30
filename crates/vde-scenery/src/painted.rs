use vde_core::{Pixels, Rgb, Size};
use vde_toolkit::config::Painted;

type Steps = [(f32, Rgb); 3];

const fn steps_of(painted: Painted) -> (f32, Steps) {
    match painted {
        Painted::Hills | Painted::Dusk => (
            160.0,
            [
                (0.0, Rgb::new(0x1d, 0x2b, 0x4a)),
                (0.6, Rgb::new(0x7b, 0x5e, 0xa7)),
                (1.0, Rgb::new(0xe8, 0xa0, 0xb0)),
            ],
        ),

        Painted::Lagoon => (
            180.0,
            [
                (0.0, Rgb::new(0x0e, 0x2a, 0x33)),
                (0.7, Rgb::new(0x1f, 0x6f, 0x6b)),
                (1.0, Rgb::new(0xc9, 0xd9, 0xa0)),
            ],
        ),

        Painted::Ember => (
            140.0,
            [
                (0.0, Rgb::new(0x2b, 0x13, 0x30)),
                (0.6, Rgb::new(0xa0, 0x37, 0x5c)),
                (1.0, Rgb::new(0xf0, 0xa0, 0x4c)),
            ],
        ),
    }
}

pub fn painted_as(painted: Painted, screen: Size) -> Pixels {
    const COARSER: i32 = 4;

    let size = Size {
        width: (screen.width / COARSER).max(2),
        height: (screen.height / COARSER).max(2),
    };
    let (degrees, steps) = steps_of(painted);
    let (across, down) = {
        let (sine, cosine) = degrees.to_radians().sin_cos();

        (sine, -cosine)
    };
    let (width, height) = (size.width as f32, size.height as f32);

    let length = (width * across).abs() + (height * down).abs();
    let mut bytes = Vec::with_capacity((size.width * size.height) as usize * Pixels::BYTES_OF_ONE);

    for y in 0..size.height {
        for x in 0..size.width {
            let from_the_middle = (x as f32 + 0.5 - width / 2.0, y as f32 + 0.5 - height / 2.0);
            let along = (from_the_middle.0 * across + from_the_middle.1 * down) / length + 0.5;
            let [red, green, blue] = between(&steps, along);

            bytes.extend([blue, green, red, u8::MAX]);
        }
    }

    Pixels { size, bytes }
}

fn between(steps: &Steps, along: f32) -> [u8; 3] {
    let [first, middle, last] = *steps;

    let ((from, near), (to, far)) = if along < middle.0 {
        (first, middle)
    } else {
        (middle, last)
    };

    let share = ((along - from) / (to - from)).clamp(0.0, 1.0);
    let part = |near: u8, far: u8| {
        (f32::from(near) + (f32::from(far) - f32::from(near)) * share).round() as u8
    };

    [
        part(near.red, far.red),
        part(near.green, far.green),
        part(near.blue, far.blue),
    ]
}

#[cfg(test)]
mod tests {
    use vde_core::Size;
    use vde_toolkit::config::Painted;

    use super::painted_as;

    #[test]
    fn a_painted_wall_goes_from_its_first_colour_to_its_last() {
        let pixels = painted_as(
            Painted::Lagoon,
            Size {
                width: 40,
                height: 400,
            },
        );
        let row = pixels.size.width as usize * 4;

        assert_eq!((pixels.size.width, pixels.size.height), (10, 100));
        assert!(pixels.bytes[2] < 0x12);
        assert!(pixels.bytes[pixels.bytes.len() - row + 2] > 0xc0);
    }
}
