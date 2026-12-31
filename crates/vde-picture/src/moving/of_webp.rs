use std::{ops::Range, sync::Arc};

use vde_core::Size;

use crate::{
    colour::Correction,
    error::{Error, Result},
    moving::{Area, Cell, Opened, Reel, Then, lasting},
    parts::{self, Part},
    read::{pixels_of, sized, still_webp},
};

const ANIMATED: u8 = 0x02;
const WITH_ALPHA: u8 = 0x10;
const FIRST_PART: usize = 12;

pub(super) struct WebPReel {
    bytes: Arc<[u8]>,
    size: Size,
    correction: Option<Correction>,
    at: usize,
    number: u32,
}

impl WebPReel {
    pub(super) fn open(bytes: &Arc<[u8]>) -> Result<Opened> {
        let header = body_of(bytes, b"VP8X").ok_or(Error::NoFrame)?;
        let [_, _, _, _, a, b, c, d, e, f] = *header.first_chunk::<10>().ok_or(Error::NoFrame)?;

        let size = sized(three([a, b, c]) as usize + 1, three([d, e, f]) as usize + 1)?;
        let loops = body_of(bytes, b"ANIM")
            .and_then(|body| body.get(4..6))
            .and_then(|body| body.try_into().ok())
            .map_or(1, u16::from_le_bytes);
        let correction = body_of(bytes, b"ICCP").and_then(Correction::of_a_profile);

        Ok(Opened {
            reel: Reel::WebP(Box::new(Self {
                bytes: Arc::clone(bytes),
                size,
                correction,
                at: FIRST_PART,
                number: 0,
            })),
            size,
            plays: (loops > 0).then_some(u32::from(loops)),
        })
    }

    pub(super) fn cell(&mut self) -> Result<Option<Cell>> {
        const HEADER: usize = 16;
        const DOES_NOT_BLEND: u8 = 0x02;
        const IS_CLEARED: u8 = 0x01;

        let Some(part) = parts::of_a_riff(&self.bytes, self.at).find(|part| &part.kind == b"ANMF")
        else {
            return Ok(None);
        };

        self.at = part.end;
        self.number += 1;

        let broken = Error::WebPFrame {
            number: self.number,
        };
        let body = &self.bytes[part.body.clone()];
        let Some(
            &[
                x0,
                x1,
                x2,
                y0,
                y1,
                y2,
                w0,
                w1,
                w2,
                h0,
                h1,
                h2,
                t0,
                t1,
                t2,
                flags,
            ],
        ) = body.first_chunk::<HEADER>()
        else {
            return Err(broken);
        };

        let (left, top) = (
            three([x0, x1, x2]) as usize * 2,
            three([y0, y1, y2]) as usize * 2,
        );
        let (width, height) = (
            three([w0, w1, w2]) as usize + 1,
            three([h0, h1, h2]) as usize + 1,
        );

        let area = Area::within(left, top, width, height, self.size);
        let is_outside = area.width != width || area.height != height;

        if !part.is_whole || is_outside {
            return Err(broken);
        }

        let alone = alone(&body[HEADER..], width, height).ok_or(broken)?;
        let still = still_webp(&alone)?;

        if still.size != area.size() {
            return Err(Error::WebPFrame {
                number: self.number,
            });
        }

        Ok(Some(Cell {
            area,
            pixels: pixels_of(
                still.size,
                &still.raw,
                still.letters,
                self.correction.as_ref(),
            ),
            then: if flags & IS_CLEARED == 0 {
                Then::Stays
            } else {
                Then::IsCleared
            },
            is_laid_over: flags & DOES_NOT_BLEND == 0,
            lasts: lasting(u64::from(three([t0, t1, t2]))),
            is_cut: false,
        }))
    }
}

pub(crate) fn is_an_animated_webp(bytes: &[u8]) -> bool {
    let mut parts = parts::of_a_riff(bytes, FIRST_PART);

    parts.next().is_some_and(|first| {
        &first.kind == b"VP8X"
            && bytes[first.body]
                .first()
                .is_some_and(|flags| flags & ANIMATED != 0)
    })
}

pub(super) fn moves(bytes: &[u8]) -> bool {
    is_an_animated_webp(bytes)
        && parts::of_a_riff(bytes, FIRST_PART)
            .filter(|part| &part.kind == b"ANMF")
            .nth(1)
            .is_some()
}

pub(crate) fn size_in_the_stream(kind: [u8; 4], body: &[u8]) -> Option<(usize, usize)> {
    match &kind {
        b"VP8 " => {
            let [_, _, _, 0x9d, 0x01, 0x2a, a, b, c, d] = *body.first_chunk::<10>()? else {
                return None;
            };
            let side = |bytes| usize::from(u16::from_le_bytes(bytes) & 0x3fff);

            Some((side([a, b]), side([c, d])))
        }

        b"VP8L" => {
            let [0x2f, a, b, c, d] = *body.first_chunk::<5>()? else {
                return None;
            };

            let packed = u32::from_le_bytes([a, b, c, d]) as usize;

            Some(((packed & 0x3fff) + 1, ((packed >> 14) & 0x3fff) + 1))
        }

        _ => None,
    }
}

fn alone(data: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let mut alpha: Option<Range<usize>> = None;
    let mut picture: Option<Part> = None;

    for part in parts::of_a_riff(data, 0) {
        if !part.is_whole {
            return None;
        }

        match &part.kind {
            b"ALPH" => alpha = Some(part.start..part.end),

            b"VP8 " | b"VP8L" => {
                picture = Some(part);
                break;
            }

            _ => {}
        }
    }

    let picture = picture?;
    let size = size_in_the_stream(picture.kind, &data[picture.body.clone()])?;

    (size == (width, height)).then_some(())?;

    let mut parts = Vec::new();

    if let Some(alpha) = alpha.filter(|_| &picture.kind == b"VP8 ") {
        let [a, b, c, _] = (width as u32 - 1).to_le_bytes();
        let [d, e, f, _] = (height as u32 - 1).to_le_bytes();

        parts.extend(b"VP8X");
        parts.extend(10_u32.to_le_bytes());
        parts.extend([WITH_ALPHA, 0, 0, 0, a, b, c, d, e, f]);
        parts.extend(&data[alpha]);
    }

    parts.extend(&data[picture.start..picture.end]);

    if parts.len() % 2 == 1 {
        parts.push(0);
    }

    let length = u32::try_from(parts.len() + 4).ok()?;

    Some([&b"RIFF"[..], &length.to_le_bytes(), b"WEBP", &parts].concat())
}

fn body_of<'a>(bytes: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    parts::of_a_riff(bytes, FIRST_PART)
        .find(|part| &part.kind == kind && part.is_whole)
        .map(|part| &bytes[part.body])
}

fn three([low, middle, high]: [u8; 3]) -> u32 {
    u32::from_le_bytes([low, middle, high, 0])
}
