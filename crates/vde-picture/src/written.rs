use std::io::{self, Write};

use vde_core::Pixels;

pub fn write_an_opaque_png(pixels: &Pixels, to: impl Write) -> io::Result<()> {
    let side = |length: i32| {
        u32::try_from(length)
            .ok()
            .filter(|length| *length > 0)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))
    };
    let mut encoder = png::Encoder::new(to, side(pixels.size.width)?, side(pixels.size.height)?);

    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);

    encoder.set_color(png::ColorType::Rgb);

    let bare: Vec<u8> = pixels
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[blue, green, red, _]| [*red, *green, *blue])
        .collect();
    let mut writer = encoder.write_header().map_err(io::Error::from)?;

    writer.write_image_data(&bare).map_err(io::Error::from)?;
    writer.finish().map_err(io::Error::from)
}

#[cfg(test)]
mod tests {
    use vde_core::{Pixels, Size};

    use super::write_an_opaque_png;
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
}
