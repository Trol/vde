use vde_stream::{Colours, Corners, Curve, Look, Nits, Offer, Picture, Pixel};
use vde_wayland::{Depth, Gamut, Light, Writing};

const MOST_NITS: u32 = 10_000;

pub fn depth_of(pixel: Pixel) -> Depth {
    match pixel {
        Pixel::Bgrx => Depth::Eight,
        Pixel::Xrgb210 => Depth::Ten,
        Pixel::RgbaF16 => Depth::Half,
    }
}

pub fn wanted(light: Option<&Light>) -> Vec<(Pixel, Colours)> {
    let is_hdr = light.is_some_and(|light| light.is_hdr);
    let is_wide = light.is_some_and(reaches_past_srgb);

    [
        (is_hdr, (Pixel::Xrgb210, Colours::PQ)),
        (is_hdr || is_wide, (Pixel::RgbaF16, Colours::LINEAR)),
        (is_wide, (Pixel::Xrgb210, Colours::P3)),
        (true, (Pixel::Bgrx, Colours::SRGB)),
    ]
    .into_iter()
    .filter_map(|(is_wanted, look)| is_wanted.then_some(look))
    .collect()
}

pub fn offered(
    wanted: &[(Pixel, Colours)],
    written_by: impl Fn(Depth) -> (Vec<u64>, bool),
) -> Vec<Look> {
    wanted
        .iter()
        .filter_map(|&(pixel, colours)| {
            let (modifiers, is_in_memory) = written_by(depth_of(pixel));

            (is_in_memory || !modifiers.is_empty()).then_some(Look {
                pixel,
                colours,
                modifiers,
                is_in_memory,
            })
        })
        .collect()
}

pub fn is_to_be_offered(agreed: Option<&Picture>, old: &Offer, new: &Offer) -> bool {
    match agreed {
        None => old != new,

        Some(picture) => {
            let of = |offer: &Offer| offer.look(picture.pixel, picture.colours).cloned();

            old.size != new.size || of(new).is_some_and(|look| of(old) != Some(look))
        }
    }
}

pub fn writing(colours: Colours, light: &Light) -> Writing {
    let gamut = match colours.corners {
        Corners::Bt709 => Gamut::Bt709,
        Corners::DisplayP3 => Gamut::DisplayP3,
        Corners::Bt2020 => Gamut::Bt2020,
    };

    match colours.curve {
        Curve::Srgb => Writing::Srgb(gamut),
        Curve::Linear => Writing::Linear(gamut),

        Curve::Pq => {
            let Nits { white, brightest } = nits_of(light);

            Writing::Pq {
                white_nits: white,
                brightest_nits: brightest,
            }
        }
    }
}

pub fn nits_of(light: &Light) -> Nits {
    let white = light.white_nits.clamp(1, MOST_NITS);
    let brightest = light.brightest_nits.clamp(white, MOST_NITS);

    Nits { white, brightest }
}

fn reaches_past_srgb(light: &Light) -> bool {
    const MARGIN_OF_A_MEASUREMENT: f64 = 20_000.0;
    const SRGB: [(i32, i32); 3] = [(640_000, 330_000), (300_000, 600_000), (150_000, 60_000)];

    let point = |(x, y): (i32, i32)| (f64::from(x), f64::from(y));
    let [red, green, blue] = SRGB.map(point);

    [light.red, light.green, light.blue]
        .map(point)
        .into_iter()
        .any(|corner| {
            [(red, green), (green, blue), (blue, red)]
                .into_iter()
                .any(|(from, to)| {
                    let (along_x, along_y) = (to.0 - from.0, to.1 - from.1);
                    let (x, y) = (corner.0 - from.0, corner.1 - from.1);

                    let outward = (along_y * x - along_x * y) / along_x.hypot(along_y);

                    outward > MARGIN_OF_A_MEASUREMENT
                })
        })
}

#[cfg(test)]
mod tests;
