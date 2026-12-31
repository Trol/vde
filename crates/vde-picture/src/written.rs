use std::io::{self, Write};

use vde_core::Pixels;

pub fn write_a_png(pixels: &Pixels, to: impl Write) -> io::Result<()> {
    if pixels.is_opaque() {
        return write_an_opaque_png(pixels, to);
    }

    encoded(pixels, png::ColorType::Rgba, &straight(pixels), to)
}

pub(crate) fn straight(pixels: &Pixels) -> Vec<u8> {
    pixels
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[blue, green, red, alpha]| {
            let unlaid = |part: u8| {
                (u32::from(part) * 255 + u32::from(alpha) / 2)
                    .checked_div(u32::from(alpha))
                    .map_or(0, |part| part.min(255) as u8)
            };

            [unlaid(red), unlaid(green), unlaid(blue), alpha]
        })
        .collect()
}

pub fn write_an_opaque_png(pixels: &Pixels, to: impl Write) -> io::Result<()> {
    let bare: Vec<u8> = pixels
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[blue, green, red, _]| [*red, *green, *blue])
        .collect();

    encoded(pixels, png::ColorType::Rgb, &bare, to)
}

fn encoded(pixels: &Pixels, colour: png::ColorType, raw: &[u8], to: impl Write) -> io::Result<()> {
    let side = |length: i32| {
        u32::try_from(length)
            .ok()
            .filter(|length| *length > 0)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))
    };
    let mut encoder = png::Encoder::new(to, side(pixels.size.width)?, side(pixels.size.height)?);

    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);

    encoder.set_color(colour);

    let mut writer = encoder.write_header().map_err(io::Error::from)?;

    writer.write_image_data(raw).map_err(io::Error::from)?;
    writer.finish().map_err(io::Error::from)
}

#[cfg(test)]
mod tests {
    use vde_core::{Pixels, Size};

    use super::{write_a_png, write_an_opaque_png};
    use crate::decoded;

    #[test]
    fn what_is_written_reads_the_same() {
        let size = Size {
            width: 3,
            height: 2,
        };

        let pixels = Pixels {
            size,
            bytes: (0..6).flat_map(|at| [at * 40, 7, 9, 255]).collect(),
        };
        let mut bytes = Vec::new();

        write_an_opaque_png(&pixels, &mut bytes).unwrap();

        assert_eq!(decoded(&bytes, 3).unwrap(), pixels);
        assert!(write_an_opaque_png(&Pixels::clear(Size::default()), Vec::new()).is_err());
    }

    #[test]
    fn what_is_see_through_stays_so() {
        let pixels = Pixels {
            size: Size {
                width: 3,
                height: 1,
            },
            bytes: vec![0, 0, 0, 0, 10, 64, 128, 128, 3, 7, 9, 255],
        };
        let mut bytes = Vec::new();

        write_a_png(&pixels, &mut bytes).unwrap();

        assert_eq!(decoded(&bytes, 3).unwrap(), pixels);
    }
}
