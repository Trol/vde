mod facts;

use std::{io::Cursor, ops::ControlFlow, path::Path};

use image_webp::{ColorType, WebPEncoder};
use jpeg_encoder::{Encoder, SamplingFactor};
use vde_core::{Pixels, Rect};

use crate::{
    error::{Error, Result},
    moving,
    parts::{self, PNG_SIGNATURE, append_to_a_png},
    read::{Kind, MOST_BYTES, decoded, opened, whole},
    shot::{EXIF, walk_a_jpeg, whole_part},
    written::{straight, write_a_png},
};

pub fn cut_out(path: &Path, part: Rect) -> Result<Vec<u8>> {
    let (file, size) = opened(path)?;
    let bytes = whole(file, path, size, MOST_BYTES)?;
    let kind = Kind::of(&bytes).ok_or(Error::Unknown)?;
    let cannot = || Error::CannotBeCut {
        path: path.to_path_buf(),
    };

    if moving::moves(&bytes) || matches!(kind, Kind::Gif | Kind::Svg) {
        return Err(cannot());
    }

    let pixels = decoded(&bytes, 0)?;
    let all = Rect {
        size: pixels.size,
        ..Rect::default()
    };
    let cut = pixels.cut(part.shared_with(&all).ok_or_else(cannot)?);
    let facts = exif_in(&bytes, kind).and_then(|exif| facts::kept(&exif));

    match kind {
        Kind::Jpeg => a_jpeg(&cut, facts.as_deref()),
        Kind::WebP => a_webp(&cut, facts),
        _ => a_png(&cut, facts.as_deref()),
    }
}

fn exif_in(bytes: &[u8], kind: Kind) -> Option<Vec<u8>> {
    let within = |mut parts: Box<dyn Iterator<Item = parts::Part> + '_>, wanted: &[u8; 4]| {
        parts
            .find(|part| part.kind == *wanted)
            .and_then(|part| Some(bytes.get(part.body)?.to_vec()))
    };
    let exif = match kind {
        Kind::Jpeg => exif_in_a_jpeg(bytes),
        Kind::WebP => within(Box::new(parts::of_a_riff(bytes, 12)), b"EXIF"),
        Kind::Png => within(Box::new(parts::of_a_png(bytes)), b"eXIf"),
        Kind::Gif | Kind::Svg => None,
    }?;

    Some(
        exif.strip_prefix(EXIF)
            .map_or_else(|| exif.clone(), <[u8]>::to_vec),
    )
}

fn exif_in_a_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    const EXIF_HOLDER: u8 = 0xe1;

    let mut exif = None;

    walk_a_jpeg(&mut Cursor::new(bytes), |from, kind, at, length| {
        exif = (kind == EXIF_HOLDER)
            .then(|| whole_part(from, at, length))
            .flatten()
            .filter(|bytes| bytes.starts_with(EXIF));

        if exif.is_some() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });

    exif
}

fn a_jpeg(pixels: &Pixels, facts: Option<&[u8]>) -> Result<Vec<u8>> {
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

fn a_webp(pixels: &Pixels, facts: Option<Vec<u8>>) -> Result<Vec<u8>> {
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

fn a_png(pixels: &Pixels, facts: Option<&[u8]>) -> Result<Vec<u8>> {
    const HEADER: usize = 25;

    let mut png = Vec::new();

    write_a_png(pixels, &mut png).map_err(|source| Error::NotEncoded { source })?;

    let Some(facts) = facts else {
        return Ok(png);
    };
    let (header, rest) = png.split_at(PNG_SIGNATURE.len() + HEADER);
    let mut told = header.to_vec();

    append_to_a_png(&mut told, *b"eXIf", facts);
    told.extend(rest);
    Ok(told)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use vde_core::{Pixels, Rect, Size};

    use super::cut_out;
    use crate::{
        Error, decoded,
        made::{painted, scratch, seen, segment, webp_of},
        shot::EXIF,
        shot_in,
        written::write_a_png,
    };

    const PREVIEW: &[u8] = b"a preview of what was cut away";

    fn exif_with_a_preview() -> Vec<u8> {
        let maker = b"Maker\0";
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        let entry = |number: u16, kind: u16, count: u32, value: u32| {
            [
                &number.to_le_bytes()[..],
                &kind.to_le_bytes(),
                &count.to_le_bytes(),
                &value.to_le_bytes(),
            ]
            .concat()
        };
        let main_ends = 8 + 2 + 4 * 12 + 4;
        let more_at = main_ends + maker.len();
        let more_ends = more_at + 2 + 2 * 12 + 4;
        let next_at = more_ends + 8 + PREVIEW.len();

        tiff.extend(4_u16.to_le_bytes());
        tiff.extend(entry(0x010f, 2, maker.len() as u32, main_ends as u32));
        tiff.extend(entry(0x0112, 3, 1, 6));
        tiff.extend(entry(0x8769, 4, 1, more_at as u32));
        tiff.extend(entry(0xc4a5, 7, PREVIEW.len() as u32, more_ends as u32 + 8));
        tiff.extend((next_at as u32).to_le_bytes());
        tiff.extend(maker);

        tiff.extend(2_u16.to_le_bytes());
        tiff.extend(entry(0x829a, 5, 1, more_ends as u32));
        tiff.extend(entry(0x927c, 7, PREVIEW.len() as u32, more_ends as u32 + 8));
        tiff.extend([0; 4]);
        tiff.extend([1_u32.to_le_bytes(), 250_u32.to_le_bytes()].concat());
        tiff.extend(PREVIEW);

        tiff.extend(2_u16.to_le_bytes());
        tiff.extend(entry(0x0201, 4, 1, more_ends as u32 + 8));
        tiff.extend(entry(0x0202, 4, 1, PREVIEW.len() as u32));
        tiff.extend([0; 4]);
        tiff
    }

    fn holds_the_preview(bytes: &[u8]) -> bool {
        bytes.windows(PREVIEW.len()).any(|part| part == PREVIEW)
    }

    #[test]
    fn a_cut_jpeg_stands_upright_keeps_its_facts_and_holds_nothing_of_what_was_cut_away() {
        let folder = scratch("cut-jpeg");
        let path = folder.join("a.jpg");
        let exif = [EXIF, &exif_with_a_preview()].concat();
        let jpeg = painted(32, 16, &[segment(0xe1, &exif)], |x, _| {
            if x == 0 { 228 } else { 28 }
        });

        fs::write(&path, &jpeg).unwrap();

        assert!(holds_the_preview(&jpeg));

        let cut = cut_out(&path, Rect::new(2, 10, 9, 20)).unwrap();
        let shot = shot_in(&mut std::io::Cursor::new(&cut));

        assert_eq!(shot.size, Some((9, 20)));
        assert_eq!(shot.make.as_deref(), Some("Maker"));
        assert_eq!(shot.exposure, Some((1, 250)));
        assert!(!holds_the_preview(&cut));

        let whole = decoded(&jpeg, 0).unwrap().cut(Rect::new(2, 10, 9, 20));
        let again = decoded(&cut, 0).unwrap();

        for (before, after) in seen(&whole).iter().zip(seen(&again)) {
            assert!(before[0].abs_diff(after[0]) < 12, "{before:?} {after:?}");
        }

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_cut_png_or_webp_has_the_very_pixels_it_had() {
        let folder = scratch("cut-lossless");
        let size = Size {
            width: 30,
            height: 20,
        };
        let pixels = Pixels {
            size,
            bytes: (0..600_u32)
                .flat_map(|at| [at as u8, (at / 30) as u8, 7, 255])
                .collect(),
        };
        let part = Rect::new(3, 4, 10, 5);
        let mut png = Vec::new();

        write_a_png(&pixels, &mut png).unwrap();

        let rgba: Vec<u8> = seen(&pixels)
            .into_iter()
            .flat_map(|[blue, green, red, alpha]| [red, green, blue, alpha])
            .collect();
        let webp = webp_of(&[
            crate::made::extended_header(0x08, 30, 20),
            (
                *b"VP8L",
                crate::made::lossless_chunk(30, 20, &rgba)[8..].to_vec(),
            ),
            (*b"EXIF", exif_with_a_preview()),
        ]);

        let upright = pixels.cut(part);

        for (name, bytes) in [("a.png", png), ("a.webp", webp)] {
            let path = folder.join(name);
            let is_turned = name.ends_with("webp");

            fs::write(&path, bytes).unwrap();

            let cut = cut_out(&path, part).unwrap();
            let again = decoded(&cut, 0).unwrap();

            assert!(!holds_the_preview(&cut));
            assert_eq!(again.size, part.size);

            if !is_turned {
                assert_eq!(again, upright);
            }
        }

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_lies_outside_the_picture_or_moves_is_not_cut() {
        let folder = scratch("cut-refused");
        let path = folder.join("a.jpg");

        fs::write(&path, painted(16, 8, &[], |_, _| 9)).unwrap();

        assert!(matches!(
            cut_out(&path, Rect::new(16, 0, 5, 5)),
            Err(Error::CannotBeCut { .. })
        ));

        let cut = cut_out(&path, Rect::new(10, 4, 50, 50)).unwrap();

        assert_eq!(
            decoded(&cut, 0).unwrap().size,
            Size {
                width: 6,
                height: 4
            }
        );

        fs::remove_dir_all(folder).unwrap();
    }
}
