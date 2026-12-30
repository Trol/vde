use std::{
    fs::File,
    io::{self, Cursor, Read},
    path::Path,
};

use image_webp::WebPDecoder;
use png::{ColorType, Transformations};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{ImageHrefResolver, Options, Resolvers, Tree},
};
use vde_core::{Pixels, Size};
use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::JpegDecoder;

use crate::error::{Error, Result};

const MOST_BYTES: u64 = 256 << 20;
const MOST_PIXELS: usize = 128 << 20;
const MOST_ACROSS: usize = 32_768;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Letters {
    Grey,
    GreyAlpha,
    Rgb,
    Rgba,
}

pub fn read(path: &Path, side: u32) -> Result<Pixels> {
    let failed = |source| Error::Read {
        path: path.to_path_buf(),
        source,
    };
    let mut bytes = Vec::new();
    let file = File::open(path).map_err(failed)?;

    if !file.metadata().map_err(failed)?.is_file() {
        return Err(failed(io::ErrorKind::InvalidInput.into()));
    }

    file.take(MOST_BYTES)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    decoded(&bytes, side)
}

pub fn decoded(bytes: &[u8], side: u32) -> Result<Pixels> {
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    const JPEG: &[u8] = b"\xff\xd8\xff";

    let is_webp = bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP");
    let start = &bytes[..bytes.len().min(1024)];
    let is_svg = [b"<svg".as_slice(), b"<?xml", b"<!DOCTYPE svg"]
        .iter()
        .any(|mark| start.windows(mark.len()).any(|part| part == *mark));

    if bytes.starts_with(PNG) {
        of_a_png(bytes)
    } else if bytes.starts_with(JPEG) {
        of_a_jpeg(bytes)
    } else if is_webp {
        of_a_webp(bytes)
    } else if is_svg {
        of_an_svg(bytes, side)
    } else {
        Err(Error::Unknown)
    }
}

fn of_a_png(bytes: &[u8]) -> Result<Pixels> {
    let failed = |source| Error::Png {
        source: Box::new(source),
    };
    let mut decoder = png::Decoder::new(Cursor::new(bytes));

    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);

    let mut reader = decoder.read_info().map_err(failed)?;

    let size = sized(reader.info().width as usize, reader.info().height as usize)?;
    let mut raw = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or(Error::TooLarge { size })?
    ];

    let info = reader.next_frame(&mut raw).map_err(failed)?;
    let letters = match info.color_type {
        ColorType::Grayscale => Letters::Grey,
        ColorType::GrayscaleAlpha => Letters::GreyAlpha,
        ColorType::Rgba => Letters::Rgba,
        ColorType::Rgb | ColorType::Indexed => Letters::Rgb,
    };

    Ok(pixels_of(size, &raw, letters))
}

fn of_a_jpeg(bytes: &[u8]) -> Result<Pixels> {
    let failed = |source| Error::Jpeg {
        source: Box::new(source),
    };
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGB)
        .set_max_width(MOST_ACROSS)
        .set_max_height(MOST_ACROSS);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);

    decoder.decode_headers().map_err(failed)?;

    let (width, height) = decoder.dimensions().unwrap_or_default();

    let size = sized(width, height)?;
    let raw = decoder.decode().map_err(failed)?;

    Ok(pixels_of(size, &raw, Letters::Rgb))
}

fn of_a_webp(bytes: &[u8]) -> Result<Pixels> {
    let failed = |source| Error::WebP {
        source: Box::new(source),
    };
    let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(failed)?;

    let (width, height) = decoder.dimensions();

    let size = sized(width as usize, height as usize)?;
    let mut raw = vec![
        0;
        decoder
            .output_buffer_size()
            .ok_or(Error::TooLarge { size })?
    ];
    let letters = if decoder.has_alpha() {
        Letters::Rgba
    } else {
        Letters::Rgb
    };

    decoder.read_image(&mut raw).map_err(failed)?;
    Ok(pixels_of(size, &raw, letters))
}

fn of_an_svg(bytes: &[u8], side: u32) -> Result<Pixels> {
    let reaches_no_file = Resolvers {
        image_href: ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            ..ImageHrefResolver::default()
        },
    };
    let tree = Tree::from_data(bytes, &Options::default(), &reaches_no_file).map_err(|source| {
        Error::Svg {
            source: Box::new(source),
        }
    })?;
    let drawn = tree.size();
    let scale = side as f32 / drawn.width().max(drawn.height());

    let (width, height) = (drawn.width() * scale, drawn.height() * scale);

    let size = sized(width.ceil() as usize, height.ceil() as usize)?;
    let mut map =
        Pixmap::new(size.width as u32, size.height as u32).ok_or(Error::TooLarge { size })?;

    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut map.as_mut(),
    );

    let mut bytes = map.take();

    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    Ok(Pixels { size, bytes })
}

fn sized(width: usize, height: usize) -> Result<Size> {
    let within = |length: usize| i32::try_from(length).unwrap_or(i32::MAX);
    let size = Size {
        width: within(width),
        height: within(height),
    };
    let is_fine = (1..=MOST_ACROSS).contains(&width)
        && (1..=MOST_ACROSS).contains(&height)
        && width * height <= MOST_PIXELS;

    if is_fine {
        Ok(size)
    } else {
        Err(Error::TooLarge { size })
    }
}

fn pixels_of(size: Size, raw: &[u8], letters: Letters) -> Pixels {
    let mut pixels = Pixels::clear(size);

    let each = pixels.bytes.as_chunks_mut::<4>().0.iter_mut();

    match letters {
        Letters::Grey => each
            .zip(raw)
            .for_each(|(pixel, grey)| *pixel = [*grey, *grey, *grey, u8::MAX]),
        Letters::GreyAlpha => each
            .zip(raw.as_chunks().0)
            .for_each(|(pixel, [grey, alpha])| *pixel = laid([*grey; 3], *alpha)),
        Letters::Rgb => each
            .zip(raw.as_chunks().0)
            .for_each(|(pixel, [red, green, blue])| *pixel = [*blue, *green, *red, u8::MAX]),

        Letters::Rgba => {
            each.zip(raw.as_chunks().0)
                .for_each(|(pixel, [red, green, blue, alpha])| {
                    *pixel = laid([*red, *green, *blue], *alpha);
                })
        }
    }

    pixels
}

fn laid([red, green, blue]: [u8; 3], alpha: u8) -> [u8; 4] {
    let times = |part: u8| ((u16::from(part) * u16::from(alpha) + 127) / 255) as u8;

    [times(blue), times(green), times(red), alpha]
}

#[cfg(test)]
mod tests {
    use vde_core::Size;

    use super::decoded;
    use crate::Error;

    const TWO: Size = Size {
        width: 2,
        height: 1,
    };

    fn png(colour: png::ColorType, raw: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();

        let mut encoder = png::Encoder::new(&mut bytes, 2, 1);

        encoder.set_color(colour);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(raw)
            .unwrap();
        bytes
    }

    #[test]
    fn a_png_is_read_whatever_its_colours_are() {
        let clear = png(png::ColorType::Rgba, &[255, 0, 0, 255, 0, 255, 0, 128]);
        let plain = png(png::ColorType::Rgb, &[1, 2, 3, 4, 5, 6]);
        let grey = png(png::ColorType::GrayscaleAlpha, &[200, 255, 200, 0]);

        let clear = decoded(&clear, 0).unwrap();

        assert_eq!(clear.size, TWO);
        assert_eq!(clear.bytes, [0, 0, 255, 255, 0, 128, 0, 128]);
        assert_eq!(
            decoded(&plain, 0).unwrap().bytes,
            [3, 2, 1, 255, 6, 5, 4, 255]
        );
        assert_eq!(
            decoded(&grey, 0).unwrap().bytes,
            [200, 200, 200, 255, 0, 0, 0, 0]
        );
    }

    #[test]
    fn an_svg_is_drawn_as_large_as_it_is_asked_for() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4">
            <rect width="4" height="4" fill="#ff0000"/></svg>"##;
        let pixels = decoded(svg, 32).unwrap();
        let at = |x: usize, y: usize| &pixels.bytes[(y * 32 + x) * 4..][..4];

        assert_eq!((pixels.size.width, pixels.size.height), (32, 16));
        assert_eq!(at(3, 3), [0, 0, 255, 255]);
        assert_eq!(at(28, 3), [0, 0, 0, 0]);
    }

    #[test]
    fn an_svg_reaches_no_other_file() {
        let path = std::env::temp_dir().join(format!("vde-picture-{}.png", std::process::id()));

        std::fs::write(&path, png(png::ColorType::Rgb, &[255; 6])).unwrap();

        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">
            <image href="{}" width="8" height="8"/></svg>"#,
            path.display()
        );
        let pixels = decoded(svg.as_bytes(), 8).unwrap();

        std::fs::remove_file(&path).unwrap();

        assert!(pixels.bytes.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn what_is_broken_or_no_picture_is_an_error_and_no_crash() {
        let whole = png(png::ColorType::Rgb, &[1, 2, 3, 4, 5, 6]);

        for end in 8..whole.len() - 13 {
            assert!(decoded(&whole[..end], 16).is_err(), "{end}");
        }

        for bytes in [
            b"".as_slice(),
            b"text",
            b"\xff\xd8\xff\xe0",
            b"RIFF\0\0\0\0WEBP",
            b"<svg",
        ] {
            assert!(decoded(bytes, 16).is_err());
        }

        assert!(matches!(decoded(b"text", 16), Err(Error::Unknown)));
    }
}
