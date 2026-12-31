use std::{
    collections::{HashMap, VecDeque},
    os::fd::BorrowedFd,
    time::Duration,
};

use vde_color::{Described, FollowedLight, LightCounts, Stored};
use vde_core::Seen;
use vde_render::{Measuring, Meter, Picture};

use crate::{
    error::{Error, Result},
    shell::SurfaceId,
};

pub trait Gauge {
    type Picture;
    type Measuring;

    fn begun(
        &self,
        idle: Option<Self::Measuring>,
        shown: &Shown<'_, Self::Picture>,
    ) -> Result<Self::Measuring>;

    fn done(measuring: &Self::Measuring) -> Option<BorrowedFd<'_>>;

    fn counted(measuring: &mut Self::Measuring) -> Result<Option<LightCounts>>;
}

pub struct Shown<'a, Of> {
    pub surface: SurfaceId,
    pub number: u64,
    pub picture: &'a Of,
    pub seen: Seen,
    pub written: Written,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Written {
    pub colours: Described,
    pub stored: Stored,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub surface: SurfaceId,
    pub before: f64,
    pub after: f64,
}

struct Light {
    written: Written,
    measured: (u64, Seen),
    followed: Option<FollowedLight>,
}

struct UnderWay<Of> {
    surface: SurfaceId,
    written: Written,
    shown_at: Duration,
    measuring: Of,
}

pub struct Lights<Of: Gauge> {
    gauge: Option<Of>,
    known: HashMap<SurfaceId, Light>,
    under_way: VecDeque<UnderWay<Of::Measuring>>,
    idle: Vec<Of::Measuring>,
}

impl Gauge for Meter {
    type Picture = Picture;
    type Measuring = Measuring;

    fn begun(
        &self,
        idle: Option<Measuring>,
        shown: &Shown<'_, Picture>,
    ) -> Result<Self::Measuring> {
        let Written { colours, stored } = shown.written;
        let mut measuring = match idle {
            Some(idle) => idle,
            None => self.measuring()?,
        };

        measuring.begin(shown.picture, shown.seen, &colours, stored)?;
        Ok(measuring)
    }

    fn done(measuring: &Measuring) -> Option<BorrowedFd<'_>> {
        measuring.done()
    }

    fn counted(measuring: &mut Measuring) -> Result<Option<LightCounts>> {
        Ok(measuring.counted()?)
    }
}

impl Light {
    fn most_light(&self) -> f64 {
        self.followed.as_ref().map_or_else(
            || self.written.colours.most_light(),
            FollowedLight::most_light,
        )
    }

    fn turned(&mut self, surface: SurfaceId, turn: impl FnOnce(&mut Self)) -> Turn {
        let before = self.most_light();

        turn(self);

        Turn {
            surface,
            before,
            after: self.most_light(),
        }
    }
}

impl<Of: Gauge> Lights<Of> {
    pub fn measured_by(gauge: Option<Of>) -> Self {
        Self {
            gauge,
            known: HashMap::new(),
            under_way: VecDeque::new(),
            idle: Vec::new(),
        }
    }

    pub fn show(&mut self, shown: &Shown<'_, Of::Picture>, room: f64, now: Duration) {
        let Shown {
            surface,
            number,
            seen,
            written,
            ..
        } = *shown;

        if self
            .known
            .get(&surface)
            .is_some_and(|light| light.written != written)
        {
            self.forget(surface);
        }

        let is_measured = self
            .known
            .get(&surface)
            .is_some_and(|light| light.measured == (number, seen));
        let Some(gauge) = &self.gauge else {
            return;
        };

        if is_measured || !written.colours.has_to_be_measured_for(room) {
            return;
        }

        match gauge.begun(self.idle.pop(), shown) {
            Ok(measuring) => self.under_way.push_back(UnderWay {
                surface,
                written,
                shown_at: now,
                measuring,
            }),

            Err(error) => {
                self.give_up(&error);
                return;
            }
        }

        self.known
            .entry(surface)
            .or_insert(Light {
                written,
                measured: (number, seen),
                followed: None,
            })
            .measured = (number, seen);
    }

    pub fn hear(&mut self, now: Duration) -> Vec<Turn> {
        let mut turns = Vec::new();

        while let Some(first) = self.under_way.front_mut() {
            match Of::counted(&mut first.measuring) {
                Ok(Some(counts)) => turns.extend(self.is_told(counts)),
                Ok(None) => break,

                Err(error) => {
                    self.give_up(&error);
                    return Vec::new();
                }
            }
        }

        for (surface, light) in &mut self.known {
            let settles = light.followed.as_ref().and_then(FollowedLight::settles_at);

            if settles.is_some_and(|settles| settles <= now) {
                turns.push(light.turned(*surface, |light| {
                    if let Some(followed) = &mut light.followed {
                        followed.settle(now);
                    }
                }));
            }
        }

        turns
    }

    pub fn settles_at(&self) -> Option<Duration> {
        self.known
            .values()
            .filter_map(|light| light.followed.as_ref()?.settles_at())
            .min()
    }

    pub fn measuring(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        self.under_way
            .iter()
            .filter_map(|under_way| Of::done(&under_way.measuring))
    }

    pub fn colours_of(&self, surface: SurfaceId, written: Written) -> Described {
        self.known
            .get(&surface)
            .filter(|light| light.written == written)
            .and_then(|light| light.followed.as_ref())
            .map_or(written.colours, |followed| {
                written.colours.reaching(followed.most_light())
            })
    }

    pub fn knows_nothing(&self) -> bool {
        self.known.is_empty()
    }

    pub fn forget(&mut self, surface: SurfaceId) {
        self.known.remove(&surface);
    }

    fn is_told(&mut self, counts: LightCounts) -> Option<Turn> {
        let UnderWay {
            surface,
            written,
            shown_at,
            measuring,
        } = self.under_way.pop_front()?;

        self.idle.push(measuring);

        let light = self
            .known
            .get_mut(&surface)
            .filter(|light| light.written == written)?;

        Some(light.turned(surface, |light| match &mut light.followed {
            Some(followed) => followed.follow(counts, shown_at),
            None => light.followed = Some(FollowedLight::since(counts, shown_at)),
        }))
    }

    fn give_up(&mut self, error: &Error) {
        tracing::warn!(
            error = error as &dyn std::error::Error,
            "the light of pictures that do not say it is no longer measured"
        );

        self.gauge = None;
        self.known.clear();
        self.under_way.clear();
        self.idle.clear();
    }
}

#[cfg(test)]
mod tests;
