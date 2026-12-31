use std::{
    io::{self, Write},
    ops::Deref,
    path::Path,
};

use image_webp::{ColorType, WebPEncoder};
use jpeg_encoder::{Encoder, SamplingFactor};
use vde_core::Pixels;

use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    WebP,
}

impl Format {
    pub fn of(path: &Path) -> Option<Self> {
        let ending = path.extension()?.to_str()?.to_ascii_lowercase();

        match ending.as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::WebP),
            _ => None,
        }
    }

    pub const fn ending(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::WebP => "webp",
        }
    }

    pub fn encoded(self, pixels: &Pixels) -> Result<Vec<u8>> {
        match self {
            Self::Jpeg => a_jpeg(pixels, None),
            Self::WebP => a_webp(pixels, None),

            Self::Png => {
                let mut png = Vec::new();

                write_a_png(pixels, &mut png).map_err(|source| Error::NotEncoded { source })?;
                Ok(png)
            }
        }
    }
}

pub fn write_a_png<Held: Deref<Target = [u8]>>(
    pixels: &Pixels<Held>,
    to: impl Write,
) -> io::Result<()> {
    if pixels.is_opaque() {
        return write_an_opaque_png(pixels, to);
    }

    encoded(pixels, png::ColorType::Rgba, &straight(pixels), to)
}

pub(crate) fn straight<Held: Deref<Target = [u8]>>(pixels: &Pixels<Held>) -> Vec<u8> {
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

pub(crate) fn a_jpeg(pixels: &Pixels, facts: Option<&[u8]>) -> Result<Vec<u8>> {
    const QUALITY: u8 = 95;

    let mut jpeg = Vec::new();

    let mut encoder = Encoder::new(&mut jpeg, QUALITY);
    let failed = |source| Error::JpegNotWritten {
        source: Box::new(source),
    };
    let side =
        |length: i32| u16::try_from(length).map_err(|_| Error::TooLarge { size: pixels.size });

    encoder.set_sampling_factor(SamplingFactor::R_4_4_4);
    encoder.set_optimized_huffman_tables(true);

    if let Some(facts) = facts {
        encoder.add_exif_metadata(facts).map_err(failed)?;
    }

    encoder
        .encode(
            &pixels.bytes,
            side(pixels.size.width)?,
            side(pixels.size.height)?,
            jpeg_encoder::ColorType::Bgra,
        )
        .map_err(failed)?;
    Ok(jpeg)
}

pub(crate) fn a_webp(pixels: &Pixels, facts: Option<Vec<u8>>) -> Result<Vec<u8>> {
    let mut webp = Vec::new();

    let mut encoder = WebPEncoder::new(&mut webp);

    if let Some(facts) = facts {
        encoder.set_exif_metadata(facts);
    }

    encoder
        .encode(
            &straight(pixels),
            pixels.size.width.cast_unsigned(),
            pixels.size.height.cast_unsigned(),
            ColorType::Rgba8,
        )
        .map_err(|source| Error::WebPNotWritten {
            source: Box::new(source),
        })?;
    Ok(webp)
}

pub fn write_an_opaque_png<Held: Deref<Target = [u8]>>(
    pixels: &Pixels<Held>,
    to: impl Write,
) -> io::Result<()> {
    let bare: Vec<u8> = pixels
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[blue, green, red, _]| [*red, *green, *blue])
        .collect();

    encoded(pixels, png::ColorType::Rgb, &bare, to)
}

fn encoded<Held>(
    pixels: &Pixels<Held>,
    colour: png::ColorType,
    raw: &[u8],
    to: impl Write,
) -> io::Result<()> {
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

    use super::{Format, write_a_png, write_an_opaque_png};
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
    fn a_picture_is_written_as_its_ending_says() {
        let size = Size {
            width: 16,
            height: 16,
        };
        let pixels = Pixels {
            size,
            bytes: [40, 90, 200, 255].repeat(256),
        };

        for (name, starts, may_differ) in [
            ("a.PNG", b"\x89PNG".as_slice(), 0),
            ("b.jpeg", b"\xff\xd8\xff", 4),
            ("c.webp", b"RIFF", 0),
        ] {
            let format = Format::of(name.as_ref()).unwrap();
            let bytes = format.encoded(&pixels).unwrap();
            let again = decoded(&bytes, 0).unwrap();

            assert!(bytes.starts_with(starts), "{name}");
            assert_eq!(
                Format::of(format!("a.{}", format.ending()).as_ref()),
                Some(format)
            );
            assert_eq!(again.size, size);

            for (before, after) in pixels.bytes.iter().zip(&again.bytes) {
                assert!(before.abs_diff(*after) <= may_differ, "{name}");
            }
        }

        assert_eq!(Format::of("d.gif".as_ref()), None);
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
