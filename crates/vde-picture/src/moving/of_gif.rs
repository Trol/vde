use std::{io::Cursor, num::NonZeroU64, sync::Arc};

use gif::{DecodeOptions, Decoder, DisposalMethod, MemoryLimit, Repeat};
use vde_core::{Pixels, Size};

use crate::{
    error::{Error, Result},
    moving::{Area, Cell, Opened, Reel, Then, lasting},
    read::{MOST_PIXELS, sized},
};

pub(super) struct GifReel {
    decoder: Decoder<Cursor<Arc<[u8]>>>,
    size: Size,
    is_looked_ahead: bool,
}

impl GifReel {
    pub(super) fn open(bytes: &Arc<[u8]>) -> Result<Opened> {
        let mut decoder = options()
            .read_info(Cursor::new(Arc::clone(bytes)))
            .map_err(failed)?;

        let screen = (usize::from(decoder.width()), usize::from(decoder.height()));
        let first = decoder
            .next_frame_info()
            .map_err(failed)?
            .ok_or(Error::NoFrame)?;

        let reaches = (
            usize::from(first.left) + usize::from(first.width),
            usize::from(first.top) + usize::from(first.height),
        );
        let size = sized(screen.0.max(reaches.0), screen.1.max(reaches.1))?;
        let plays = match decoder.repeat() {
            Repeat::Infinite => None,
            Repeat::Finite(again) => Some(u32::from(again) + 1),
        };

        Ok(Opened {
            reel: Reel::Gif(Box::new(Self {
                decoder,
                size,
                is_looked_ahead: true,
            })),
            size,
            plays,
        })
    }

    pub(super) fn cell(&mut self) -> Result<Option<Cell>> {
        const TICK: u64 = 10;

        if !std::mem::take(&mut self.is_looked_ahead)
            && self.decoder.next_frame_info().map_err(failed)?.is_none()
        {
            return Ok(None);
        }

        let Some(frame) = self.decoder.current_frame_info() else {
            return Ok(None);
        };

        let (width, height) = (usize::from(frame.width), usize::from(frame.height));
        let is_interlaced = frame.interlaced;
        let transparent = frame.transparent;
        let lasts = lasting(u64::from(frame.delay) * TICK);
        let then = match frame.dispose {
            DisposalMethod::Any | DisposalMethod::Keep => Then::Stays,
            DisposalMethod::Background => Then::IsCleared,
            DisposalMethod::Previous => Then::IsRestored,
        };

        let area = Area::within(
            usize::from(frame.left),
            usize::from(frame.top),
            width,
            height,
            self.size,
        );

        if width > 0 && height > 0 {
            sized(width, height)?;
        }

        let mut colours = [[0; 4]; 256];

        for (index, [red, green, blue]) in self
            .decoder
            .palette()
            .map_err(failed)?
            .as_chunks()
            .0
            .iter()
            .take(colours.len())
            .enumerate()
        {
            colours[index] = [*blue, *green, *red, u8::MAX];
        }

        if let Some(transparent) = transparent {
            colours[usize::from(transparent)] = [0; 4];
        }

        let mut pixels = Pixels::clear(area.size());
        let mut row = vec![0; width];
        let mut is_cut = false;

        for place in rows(height, is_interlaced) {
            if width == 0 || (!is_interlaced && place >= area.height) {
                break;
            }

            match self.decoder.fill_buffer(&mut row) {
                Ok(true) => {}
                Ok(false) => break,

                Err(_) => {
                    is_cut = true;
                    break;
                }
            }

            if place < area.height {
                let into = &mut pixels.bytes[place * area.width * 4..][..area.width * 4];

                for (pixel, index) in into.as_chunks_mut::<4>().0.iter_mut().zip(&row) {
                    *pixel = colours[usize::from(*index)];
                }
            }
        }

        Ok(Some(Cell {
            area,
            pixels,
            then,
            is_laid_over: true,
            lasts,
            is_cut,
        }))
    }
}

pub(super) fn moves(bytes: &[u8]) -> bool {
    let mut options = options();

    options.skip_frame_decoding(true);

    let Ok(mut decoder) = options.read_info(bytes) else {
        return false;
    };

    (0..2).all(|_| matches!(decoder.next_frame_info(), Ok(Some(_))))
}

fn options() -> DecodeOptions {
    let mut options = DecodeOptions::new();

    if let Some(most) = NonZeroU64::new(MOST_PIXELS as u64) {
        options.set_memory_limit(MemoryLimit::Bytes(most));
    }

    options
}

fn rows(height: usize, is_interlaced: bool) -> impl Iterator<Item = usize> {
    const PASSES: [(usize, usize); 4] = [(0, 8), (4, 8), (2, 4), (1, 2)];
    const PLAIN: [(usize, usize); 1] = [(0, 1)];

    let passes: &[(usize, usize)] = if is_interlaced { &PASSES } else { &PLAIN };

    passes
        .iter()
        .flat_map(move |(from, step)| (*from..height).step_by(*step))
}

fn failed(source: gif::DecodingError) -> Error {
    Error::Gif {
        source: Box::new(source),
    }
}
