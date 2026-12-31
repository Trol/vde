use std::io::Cursor;

use png::{BitDepth, ColorType, Limits, Transformations};
use vde_core::{Rect, Size};

use crate::{
    error::{Error, Result},
    parts::{self, PNG_SIGNATURE, Part, append_to_a_png},
    read::{MOST_BYTES, MOST_PIXELS, sized},
    shot::{EXIF, shot_in},
    turn::{Side, Turn},
    turning::exif,
};

#[derive(Debug)]
pub(crate) struct Stored {
    pub(crate) size: Size,
    colour: ColorType,
    depth: BitDepth,
    palette: Option<Vec<u8>>,
    raw: Vec<u8>,
}

impl Stored {
    pub(crate) fn turned(&self, turn: Turn) -> Self {
        let bits = self.colour.samples() * self.depth as usize;
        let size = turn.size_of(self.size);
        let (wide, tall) = (self.size.width as usize, self.size.height as usize);

        let raw = match bits {
            8 => laid::<1>(&self.raw, wide, turn),
            16 => laid::<2>(&self.raw, wide, turn),
            24 => laid::<3>(&self.raw, wide, turn),
            32 => laid::<4>(&self.raw, wide, turn),
            48 => laid::<6>(&self.raw, wide, turn),
            64 => laid::<8>(&self.raw, wide, turn),

            _ => {
                let apart = unpacked(&self.raw, wide, tall, bits);

                packed(&laid::<1>(&apart, wide, turn), size.width as usize, bits)
            }
        };

        Self {
            size,
            colour: self.colour,
            depth: self.depth,
            palette: self.palette.clone(),
            raw,
        }
    }

    pub(crate) fn cut(&self, part: Rect) -> Self {
        let pixel = self.colour.samples() * self.depth as usize / 8;
        let line = self.size.width as usize * pixel;
        let (left, wide) = (
            part.origin.x as usize * pixel,
            part.size.width as usize * pixel,
        );

        let raw = self
            .raw
            .chunks(line)
            .skip(part.origin.y as usize)
            .take(part.size.height as usize)
            .flat_map(|row| &row[left..left + wide])
            .copied()
            .collect();

        Self {
            size: part.size,
            colour: self.colour,
            depth: self.depth,
            palette: self.palette.clone(),
            raw,
        }
    }

    pub(crate) fn encoded(&self) -> Result<Vec<u8>> {
        let failed = |source| Error::PngNotWritten {
            source: Box::new(source),
        };
        let mut bytes = Vec::new();

        let mut encoder = png::Encoder::new(
            &mut bytes,
            self.size.width.unsigned_abs(),
            self.size.height.unsigned_abs(),
        );

        encoder.set_color(self.colour);
        encoder.set_depth(self.depth);

        if let Some(palette) = &self.palette {
            encoder.set_palette(palette.as_slice());
        }

        let mut writer = encoder.write_header().map_err(failed)?;

        writer.write_image_data(&self.raw).map_err(failed)?;
        writer.finish().map_err(failed)?;

        Ok(bytes)
    }
}

pub(super) fn turned(bytes: &[u8], side: Side) -> Result<Option<Vec<u8>>> {
    let parts: Vec<Part> = parts::of_a_png(bytes)
        .scan(false, |has_ended, part| {
            let is_wanted = !*has_ended;

            *has_ended |= &part.kind == b"IEND";
            is_wanted.then_some(part)
        })
        .collect();
    let can_be_turned = parts.first().is_some_and(|part| &part.kind == b"IHDR")
        && parts.last().is_some_and(|part| &part.kind == b"IEND")
        && parts.iter().all(|part| part.is_whole)
        && !parts.iter().any(|part| &part.kind == b"acTL")
        && parts.iter().all(|part| {
            is_ancillary(part.kind) || [b"IHDR", b"PLTE", b"IDAT", b"IEND"].contains(&&part.kind)
        });

    if !can_be_turned {
        return Ok(None);
    }

    let held = shot_in(&mut Cursor::new(bytes)).turn;
    let turn = held.then(side);
    let new = stored(bytes)?.turned(turn).encoded()?;

    let new_parts: Vec<Part> = parts::of_a_png(&new).collect();
    let mut turned = PNG_SIGNATURE.to_vec();
    let mut has_the_picture = false;

    for part in &parts {
        let whole = &bytes[part.start..part.end];
        let body = &bytes[part.body.clone()];

        match &part.kind {
            b"IHDR" | b"IDAT" => {
                let is_wanted =
                    &part.kind == b"IHDR" || !std::mem::replace(&mut has_the_picture, true);

                for new_part in new_parts
                    .iter()
                    .filter(|new_part| is_wanted && new_part.kind == part.kind)
                {
                    turned.extend(&new[new_part.start..new_part.end]);
                }
            }

            b"pHYs" | b"sCAL" if turn.swaps_sides => match with_sides_swapped(part.kind, body) {
                Some(swapped) => append_to_a_png(&mut turned, part.kind, &swapped),
                None => turned.extend(whole),
            },

            b"eXIf" => {
                let prefix = if body.starts_with(EXIF) {
                    EXIF.len()
                } else {
                    0
                };

                match exif::set_to(&body[prefix..], Turn::default()) {
                    Some(upright) => {
                        append_to_a_png(
                            &mut turned,
                            part.kind,
                            &[&body[..prefix], &upright].concat(),
                        );
                    }

                    None if held == Turn::default() => turned.extend(whole),
                    None => {}
                }
            }

            kind => {
                if is_still_true(*kind) {
                    turned.extend(whole);
                }
            }
        }
    }

    if let Some(end) = parts.last() {
        turned.extend(&bytes[end.end..]);
    }

    Ok(Some(turned))
}

pub(crate) fn with_sides_swapped(kind: [u8; 4], body: &[u8]) -> Option<Vec<u8>> {
    match &kind {
        b"pHYs" if body.len() == 9 => Some([&body[4..8], &body[..4], &body[8..]].concat()),
        b"sCAL" => swapped_scale(body),
        _ => None,
    }
}

pub(crate) fn stored(bytes: &[u8]) -> Result<Stored> {
    let failed = |source| Error::Png {
        source: Box::new(source),
    };
    let limits = Limits {
        bytes: MOST_BYTES as usize,
    };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);

    decoder.set_transformations(Transformations::IDENTITY);

    let mut reader = decoder.read_info().map_err(failed)?;

    let info = reader.info();

    let size = sized(info.width as usize, info.height as usize)?;
    let (colour, depth) = (info.color_type, info.bit_depth);
    let palette = info.palette.as_ref().map(|palette| palette.to_vec());
    let length = reader
        .output_buffer_size()
        .filter(|length| *length <= MOST_PIXELS * 4)
        .ok_or(Error::TooLarge { size })?;
    let mut raw = vec![0; length];

    reader.next_frame(&mut raw).map_err(failed)?;
    reader.finish().map_err(failed)?;

    Ok(Stored {
        size,
        colour,
        depth,
        palette,
        raw,
    })
}

fn laid<const N: usize>(raw: &[u8], wide: usize, turn: Turn) -> Vec<u8> {
    let mut laid = vec![0; raw.len()];

    turn.lay(raw.as_chunks::<N>().0, wide, laid.as_chunks_mut::<N>().0);
    laid
}

fn unpacked(raw: &[u8], wide: usize, tall: usize, bits: usize) -> Vec<u8> {
    let line = (wide * bits).div_ceil(8);
    let mask = u8::MAX >> (8 - bits);

    raw.chunks(line)
        .take(tall)
        .flat_map(|row| {
            (0..wide).map(move |x| {
                let at = x * bits;

                (row[at / 8] >> (8 - bits - at % 8)) & mask
            })
        })
        .collect()
}

fn packed(apart: &[u8], wide: usize, bits: usize) -> Vec<u8> {
    apart
        .chunks(wide)
        .flat_map(|row| {
            row.chunks(8 / bits).map(|together| {
                together.iter().enumerate().fold(0, |byte, (place, value)| {
                    byte | value << (8 - bits - place * bits)
                })
            })
        })
        .collect()
}

fn is_ancillary(kind: [u8; 4]) -> bool {
    kind[0].is_ascii_lowercase()
}

fn is_still_true(kind: [u8; 4]) -> bool {
    const KNOWN: [&[u8; 4]; 19] = [
        b"PLTE", b"IEND", b"cHRM", b"gAMA", b"iCCP", b"sBIT", b"sRGB", b"cICP", b"mDCV", b"cLLI",
        b"bKGD", b"hIST", b"tRNS", b"pHYs", b"sPLT", b"tIME", b"sCAL", b"oFFs", b"pCAL",
    ];
    const WORDS: [&[u8; 4]; 4] = [b"tEXt", b"zTXt", b"iTXt", b"sTER"];

    let is_safe_to_copy = kind[3].is_ascii_lowercase();

    is_safe_to_copy || KNOWN.contains(&&kind) || WORDS.contains(&&kind)
}

fn swapped_scale(body: &[u8]) -> Option<Vec<u8>> {
    let (unit, numbers) = body.split_first()?;
    let middle = numbers.iter().position(|byte| *byte == 0)?;

    let (width, height) = (&numbers[..middle], &numbers[middle + 1..]);

    Some([&[*unit][..], height, &[0], width].concat())
}
