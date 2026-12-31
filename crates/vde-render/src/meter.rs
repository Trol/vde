use std::{os::fd::BorrowedFd, rc::Rc};

use vde_color::{Described, LightCounts, Signal, Stored};
use vde_core::Seen;
use vde_vk::{Gauge, Gauging, LIGHT_STEPS, MeasuredCurve, Pipelines, Written};

use crate::{
    canvas::{narrowed, stored_in, yuv_in},
    error::{Error, Result},
    picture::Picture,
};

const _: () = assert!(LIGHT_STEPS == vde_color::LIGHT_STEPS);

pub struct Meter {
    gauge: Rc<Gauge>,
}

pub struct Measuring {
    gauging: Gauging,
    picture: Option<Picture>,
}

impl Meter {
    pub(crate) fn new(pipelines: &Rc<Pipelines>) -> Result<Self> {
        Ok(Self {
            gauge: Gauge::new(pipelines)?,
        })
    }

    pub fn measuring(&self) -> Result<Measuring> {
        Ok(Measuring {
            gauging: Gauging::new(&self.gauge)?,
            picture: None,
        })
    }
}

impl Measuring {
    pub fn begin(
        &mut self,
        picture: &Picture,
        seen: Seen,
        colours: &Described,
        stored: Stored,
    ) -> Result<()> {
        let texture = &picture.texture;
        let into_light = colours.into_light().ok_or(Error::NoCorrection)?;
        let written = if texture.is_in_yuv() {
            Written::Yuv(yuv_in(texture, stored))
        } else {
            Written::Rgb(stored_in(texture, stored))
        };

        let curve = match colours.signal {
            Signal::Linear => MeasuredCurve::Linear,
            _ => MeasuredCurve::Pq,
        };

        if self.picture.is_some() {
            return Err(vde_vk::Error::StillMeasuring.into());
        }

        self.picture = Some(picture.clone());
        Ok(self
            .gauging
            .measure(texture, seen, &written, curve, narrowed(&into_light))?)
    }

    pub fn done(&self) -> Option<BorrowedFd<'_>> {
        self.gauging.done()
    }

    pub fn counted(&mut self) -> Result<Option<LightCounts>> {
        let counts = self.gauging.counted()?;

        if counts.is_some() {
            self.picture = None;
        }

        Ok(counts.map(LightCounts::new))
    }
}
