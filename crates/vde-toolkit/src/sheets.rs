use std::os::fd::OwnedFd;

use vde_color::Display;
use vde_core::{DmaBuf, Rect, Size};
use vde_render::{Canvas, Half, Renderer, Scene};
use vde_wayland::{Buffer, Window};

use crate::error::{Error, Result};

struct Sheet {
    half: Half,
    is_free: bool,
    buffer: Buffer,
}

pub struct Sheets {
    pub size: Size,
    sheets: [Sheet; 2],
    canvas: Canvas,
}

impl Sheets {
    pub fn format_for(wire: &Window) -> Result<u32> {
        [DmaBuf::ARGB8888, DmaBuf::XRGB8888]
            .into_iter()
            .find(|format| !wire.layouts(*format).is_empty())
            .ok_or(Error::NoPictures)
    }

    pub fn new(renderer: &Renderer, wire: &mut Window, size: Size, format: u32) -> Result<Self> {
        let taken = wire.layouts(format);
        let mut common = renderer.modifiers(size)?;

        common.retain(|modifier| taken.contains(modifier));

        if common.is_empty() {
            return Err(Error::NoCommonLayout);
        }

        let canvas = renderer.canvas(size, &common, &Display::SRGB)?;
        let mut sheet = |half| {
            let drawn = DmaBuf {
                format,
                ..canvas.exported(half)?
            };

            Ok::<_, Error>(Sheet {
                half,
                is_free: true,
                buffer: wire.buffer(&drawn).ok_or(Error::NoPictures)?,
            })
        };

        Ok(Self {
            size,
            sheets: [sheet(Half::First)?, sheet(Half::Second)?],
            canvas,
        })
    }

    pub fn has_a_free_one(&self) -> bool {
        self.sheets.iter().any(|sheet| sheet.is_free)
    }

    pub fn are_all_free(&self) -> bool {
        self.sheets.iter().all(|sheet| sheet.is_free)
    }

    pub fn draw(&mut self, scene: &Scene) -> Result<Option<(usize, Option<OwnedFd>)>> {
        let Some(at) = self.sheets.iter().position(|sheet| sheet.is_free) else {
            return Ok(None);
        };
        let done = self.canvas.draw(scene, self.sheets[at].half)?;

        self.sheets[at].is_free = false;
        Ok(Some((at, done)))
    }

    pub fn changed(&self) -> &[Rect] {
        self.canvas.changed()
    }

    pub fn buffer(&self, at: usize) -> &Buffer {
        &self.sheets[at].buffer
    }

    pub fn was_freed(&mut self, number: u64) {
        for sheet in &mut self.sheets {
            sheet.is_free |= sheet.buffer.number == number;
        }
    }
}
