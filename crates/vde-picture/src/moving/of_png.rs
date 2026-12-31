use std::{io::Cursor, sync::Arc};

use png::{BlendOp, DisposeOp, Limits, Reader, Transformations};
use vde_core::Size;

use crate::{
    colour::Correction,
    error::{Error, Result},
    moving::{Area, Cell, Opened, Reel, Then, lasting},
    parts,
    read::{Letters, MOST_BYTES, correction_of_a_png, pixels_of, sized},
};

pub(super) struct PngReel {
    reader: Reader<Cursor<Arc<[u8]>>>,
    size: Size,
    correction: Option<Correction>,
    raw: Vec<u8>,
    frames_left: u32,
    is_at_a_frame: bool,
}

impl PngReel {
    pub(super) fn open(bytes: &Arc<[u8]>) -> Result<Opened> {
        let limits = Limits {
            bytes: MOST_BYTES as usize,
        };
        let mut decoder = png::Decoder::new_with_limits(Cursor::new(Arc::clone(bytes)), limits);

        decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);

        let reader = decoder.read_info().map_err(failed)?;
        let info = reader.info();

        let size = sized(info.width as usize, info.height as usize)?;
        let animation = info.animation_control.ok_or(Error::NoFrame)?;
        let is_at_a_frame = info.frame_control.is_some();
        let correction = correction_of_a_png(info);
        let raw = vec![
            0;
            reader
                .output_buffer_size()
                .ok_or(Error::TooLarge { size })?
        ];

        Ok(Opened {
            reel: Reel::Png(Box::new(Self {
                reader,
                size,
                correction,
                raw,
                frames_left: animation.num_frames,
                is_at_a_frame,
            })),
            size,
            plays: (animation.num_plays > 0).then_some(animation.num_plays),
        })
    }

    pub(super) fn cell(&mut self) -> Result<Option<Cell>> {
        if self.frames_left == 0 {
            return Ok(None);
        }

        self.frames_left -= 1;

        if !std::mem::take(&mut self.is_at_a_frame) {
            self.reader.next_frame_info().map_err(failed)?;
        }

        let drawn = self.reader.next_frame(&mut self.raw).map_err(failed)?;
        let info = self.reader.info();
        let control = info.frame_control.ok_or(Error::NoFrame)?;

        let size = sized(drawn.width as usize, drawn.height as usize)?;
        let (width, height) = (drawn.width as usize, drawn.height as usize);

        let area = Area::within(
            control.x_offset as usize,
            control.y_offset as usize,
            width,
            height,
            self.size,
        );

        if area.size() != size {
            return Err(Error::TooLarge { size });
        }

        let stride = if info.interlaced {
            self.reader
                .output_line_size(info.width)
                .ok_or(Error::TooLarge { size })?
        } else {
            drawn.line_size
        };
        let line = drawn.line_size;

        for row in 1..height {
            let from = row * stride;

            self.raw.copy_within(from..from + line, row * line);
        }

        let denominator = match control.delay_den {
            0 => 100,
            denominator => u64::from(denominator),
        };

        Ok(Some(Cell {
            area,
            pixels: pixels_of(
                size,
                &self.raw[..line * height],
                Letters::of(drawn.color_type),
                self.correction.as_ref(),
            ),
            then: match control.dispose_op {
                DisposeOp::None => Then::Stays,
                DisposeOp::Background => Then::IsCleared,
                DisposeOp::Previous => Then::IsRestored,
            },
            is_laid_over: control.blend_op == BlendOp::Over,
            lasts: lasting(u64::from(control.delay_num) * 1000 / denominator),
            is_cut: false,
        }))
    }
}

pub(super) fn moves(bytes: &[u8]) -> bool {
    let is_animated = parts::of_a_png(bytes)
        .take_while(|part| &part.kind != b"IDAT")
        .any(|part| &part.kind == b"acTL");

    is_animated
        && parts::of_a_png(bytes)
            .filter(|part| &part.kind == b"fcTL")
            .nth(1)
            .is_some()
}

fn failed(source: png::DecodingError) -> Error {
    Error::Png {
        source: Box::new(source),
    }
}
