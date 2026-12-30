use vde_core::{Point, Scale, Size};

const CORNERS: [(f64, f64); 7] = [
    (0.0, 0.0),
    (0.0, 16.0),
    (3.8, 12.6),
    (6.4, 18.6),
    (8.9, 17.5),
    (6.3, 11.6),
    (11.4, 11.6),
];
const RIM: f64 = 1.1;

pub const SIZE: Size = Size {
    width: 16,
    height: 24,
};
pub const TIP: Point = Point { x: 2, y: 2 };

pub fn drawn(pixels: &mut [u8], scale: Scale) {
    const SAMPLES: u32 = 4;

    let width = scale.to_physical(SIZE.width) as usize;

    for (at, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (at % width, at / width);
        let mut covered = 0;
        let mut white = 0;

        for sample in 0..SAMPLES * SAMPLES {
            let within = |step: u32| (f64::from(step) + 0.5) / f64::from(SAMPLES);
            let place = (
                (x as f64 + within(sample % SAMPLES)) / scale.factor() - f64::from(TIP.x),
                (y as f64 + within(sample / SAMPLES)) / scale.factor() - f64::from(TIP.y),
            );
            let is_inside = holds(place);

            if is_inside || away_from(place) <= RIM {
                covered += 1;
                white += u32::from(!is_inside);
            }
        }

        let share = |part: u32| (part * 255 / (SAMPLES * SAMPLES)) as u8;

        *pixel = [share(white), share(white), share(white), share(covered)];
    }
}

fn sides() -> impl Iterator<Item = ((f64, f64), (f64, f64))> {
    CORNERS.into_iter().zip(CORNERS.into_iter().cycle().skip(1))
}

fn holds((x, y): (f64, f64)) -> bool {
    sides()
        .filter(|((from_x, from_y), (to_x, to_y))| {
            (*from_y > y) != (*to_y > y)
                && x < (to_x - from_x) * (y - from_y) / (to_y - from_y) + from_x
        })
        .count()
        % 2
        == 1
}

fn away_from((x, y): (f64, f64)) -> f64 {
    sides()
        .map(|((from_x, from_y), (to_x, to_y))| {
            let (way_x, way_y) = (to_x - from_x, to_y - from_y);

            let along =
                ((x - from_x) * way_x + (y - from_y) * way_y) / way_x.mul_add(way_x, way_y * way_y);
            let along = along.clamp(0.0, 1.0);

            (x - from_x - along * way_x).hypot(y - from_y - along * way_y)
        })
        .fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use vde_core::Scale;

    use super::{SIZE, TIP, drawn};

    #[test]
    fn the_arrow_is_dark_in_a_white_rim_and_clear_around_it() {
        const TWICE: i32 = 2;

        let scale = Scale::nearest(TWICE.into()).unwrap();
        let mut pixels = vec![0x77; (SIZE.width * SIZE.height * 4 * TWICE * TWICE) as usize];

        drawn(&mut pixels, scale);

        let pixel = |x: i32, y: i32| {
            let at = ((y * TWICE * SIZE.width * TWICE + x * TWICE) * 4) as usize;

            [pixels[at], pixels[at + 3]]
        };

        assert_eq!(pixel(TIP.x + 2, TIP.y + 8), [0, 255]);
        assert_eq!(pixel(TIP.x - 1, TIP.y + 8), [255, 255]);
        assert_eq!(pixel(SIZE.width - 1, 0), [0, 0]);
        assert_eq!(pixel(SIZE.width - 1, SIZE.height - 1), [0, 0]);
    }
}
