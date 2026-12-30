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
use rustix::fs::{CWD, FileType, Mode, OFlags, fstat, openat};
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
    let (file, size) = opened(path)?;
    let bytes = whole(file, path, size, MOST_BYTES)?;

    decoded(&bytes, side)
}

pub(crate) fn whole(file: File, path: &Path, size: u64, most: u64) -> Result<Vec<u8>> {
    let too_big = || Error::TooBig {
        path: path.to_path_buf(),
        most,
    };

    if size > most {
        return Err(too_big());
    }

    let mut bytes = Vec::new();

    file.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?;

    if bytes.len() as u64 > most {
        return Err(too_big());
    }

    Ok(bytes)
}

pub fn opened(path: &Path) -> Result<(File, u64)> {
    let failed = |source| Error::Read {
        path: path.to_path_buf(),
        source,
    };
    let fd = openat(
        CWD,
        path,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|errno| failed(io::Error::from(errno)))?;

    let told = fstat(&fd).map_err(|errno| failed(io::Error::from(errno)))?;

    if FileType::from_raw_mode(told.st_mode) != FileType::RegularFile {
        return Err(Error::NotAFile {
            path: path.to_path_buf(),
        });
    }

    Ok((
        File::from(fd),
        u64::try_from(told.st_size).unwrap_or(u64::MAX),
    ))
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

pub(crate) fn of_a_jpeg(bytes: &[u8]) -> Result<Pixels> {
    let failed = |source| Error::Jpeg {
        source: Box::new(source),
    };
    let mut decoder = jpeg_decoder(bytes);

    decoder.decode_headers().map_err(failed)?;

    let (width, height) = decoder.dimensions().unwrap_or_default();

    let size = sized(width, height)?;
    let raw = decoder.decode().map_err(failed)?;

    Ok(pixels_of(size, &raw, Letters::Rgb))
}

pub(crate) fn jpeg_size(bytes: &[u8]) -> Option<Size> {
    let mut decoder = jpeg_decoder(bytes);

    decoder.decode_headers().ok()?;

    let (width, height) = decoder.dimensions()?;

    sized(width, height).ok()
}

fn jpeg_decoder(bytes: &[u8]) -> JpegDecoder<ZCursor<&[u8]>> {
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGB)
        .set_max_width(MOST_ACROSS)
        .set_max_height(MOST_ACROSS);

    JpegDecoder::new_with_options(ZCursor::new(bytes), options)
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
    use std::{
        env, fs,
        process::{self, Command},
        sync::mpsc,
        thread,
        time::Duration,
    };

    use vde_core::Size;

    use super::{MOST_BYTES, decoded, read};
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

    #[test]
    fn a_named_pipe_is_refused_without_waiting() {
        let path = env::temp_dir().join(format!("vde-picture-fifo-{}", process::id()));
        let _ = fs::remove_file(&path);

        assert!(
            Command::new("mkfifo")
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );

        let (sent, received) = mpsc::channel();
        let target = path.clone();

        thread::spawn(move || {
            let _ = sent.send(matches!(read(&target, 32), Err(Error::NotAFile { .. })));
        });

        let result = received.recv_timeout(Duration::from_millis(500));
        let _ = fs::remove_file(&path);

        assert_eq!(result, Ok(true));
    }

    #[test]
    fn a_file_larger_than_the_bound_is_refused() {
        let path = env::temp_dir().join(format!("vde-picture-big-{}", process::id()));
        let file = fs::File::create(&path).unwrap();

        file.set_len(MOST_BYTES + 1).unwrap();

        let result = read(&path, 32);

        fs::remove_file(&path).unwrap();

        assert!(matches!(result, Err(Error::TooBig { most, .. }) if most == MOST_BYTES));
    }
}
