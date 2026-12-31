use std::{
    fs::File,
    io::{self, Write},
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, memfd_create},
    io::Errno,
};
use vde_core::{DeviceNumber, DmaBuf, Size};
use vde_render::Lender;
use vde_stream::{Colours, Memory, News, Offer, Picture, Pixel, Source};
use vde_wayland::{Cast, CastNews, Depth, Pace, Sheet, ToCast};

use crate::{
    error::{Error, Result},
    looks,
    negotiation::Negotiation,
};

pub struct Film {
    what: ToCast,
    cast: Cast,
    source: Source,
    lender: Option<Lender>,
    negotiation: Negotiation,
    sheets: Vec<Sheet>,
    under_way: Option<usize>,
    taken: Option<(usize, Instant)>,
    pace: Pace,
    shown_at: Option<Instant>,
    is_wanted_again: bool,
}

impl Film {
    pub fn of(what: &ToCast, has_the_pointer: bool) -> Result<Self> {
        let mut cast = Cast::of(what, has_the_pointer)?.ok_or(Error::NotThere)?;

        cast.hears_of_the_light()?;

        let lender = Lender::open(cast.device().map(DeviceNumber::of))
            .inspect_err(|error| eprintln!("vde-cast: pictures are not shared by a GPU: {error}"))
            .ok();

        let offer = offer_of(&cast, lender.as_ref(), what, None).ok_or(Error::NotThere)?;
        let mut source = Source::offered("vde-screen", offer.clone())?;

        if let Some(light) = cast.light() {
            source.tells_of_the_light(looks::nits_of(&light))?;
        }

        Ok(Self {
            what: what.clone(),
            source,
            cast,
            lender,
            negotiation: Negotiation::of(offer),
            sheets: Vec::new(),
            under_way: None,
            taken: None,
            pace: Pace::default(),
            shown_at: None,
            is_wanted_again: false,
        })
    }

    pub fn runs(mut self) -> Result<()> {
        loop {
            let mut may_have_changed = false;

            for news in self.cast.look()? {
                match news {
                    CastNews::Sized(_) => may_have_changed = true,

                    CastNews::Lit(_) => {
                        self.follows_the_light()?;
                        may_have_changed = true;
                    }

                    CastNews::Taken { shown } => {
                        self.source.changed(self.cast.changed());
                        self.pace.saw_one(shown);
                        self.taken = self.under_way.take().map(|at| (at, shown));
                    }

                    CastNews::Failed => self.under_way = None,
                    CastNews::Over => return Ok(()),
                }
            }

            if may_have_changed {
                self.may_have_changed()?;
            }

            loop {
                let news = self.source.look()?;

                if news.is_empty() {
                    break;
                }

                for news in news {
                    self.hear(news)?;
                }
            }

            self.show_what_was_taken()?;
            self.take_the_next()?;

            if !self.waits()? {
                return Ok(());
            }
        }
    }

    fn hear(&mut self, news: News) -> Result<()> {
        match news {
            News::Named { node, serial } => {
                let Size { width, height } = self.negotiation.offered().size;
                let serial = serial.unwrap_or_default();
                let mut out = io::stdout().lock();

                writeln!(out, "{node} {serial} {width} {height}")
                    .and_then(|()| out.flush())
                    .map_err(|source| Error::NotTold { source })?;
            }

            News::Choose {
                pixel,
                modifiers,
                size,
            } => {
                let lent = self
                    .lender
                    .as_ref()
                    .map(|lender| lender.lend_in(size, lent_depth(pixel), &modifiers));

                match lent {
                    Some(Ok(memory)) => self.source.settles_on(memory.modifier)?,
                    _ => self.does_without_the_gpu()?,
                }
            }

            News::Needs { count, of } => {
                self.negotiation.forgets_the_renewal();
                self.forget_the_sheets();
                self.pace = Pace::of(of.at_most_a_second);
                self.writes(of.colours)?;

                match self.memory_for(count, &of) {
                    Ok(memory) => self.source.give(&memory)?,

                    Err(error) => {
                        eprintln!("vde-cast: pictures are not shared by the GPU: {error}");
                        self.does_without_the_gpu()?;
                    }
                }

                self.may_have_changed()?;
            }

            News::Runs(true) => {
                self.under_way = None;
                self.taken = None;
                self.cast.begin_anew();
            }

            News::Runs(false) => {}
            News::Joined => self.is_wanted_again = true,

            News::Refused => {
                if !self.negotiation.is_renewing() {
                    self.may_have_changed()?;
                }
            }

            News::Dropped => {
                self.negotiation.forgets_the_renewal();
                self.may_have_changed()?;
            }
        }

        Ok(())
    }

    fn forget_the_sheets(&mut self) {
        self.sheets.clear();
        self.under_way = None;
        self.taken = None;
    }

    fn does_without_the_gpu(&mut self) -> Result<()> {
        self.lender = None;

        let mut offer = self.negotiation.offered().clone();

        for look in &mut offer.looks {
            look.modifiers.clear();
        }

        offer.looks.retain(|look| look.is_in_memory);

        let agreed = self.agreed_on();

        self.negotiation.offers_anew(agreed, offer.clone());
        self.source.offer(offer)?;
        Ok(())
    }

    fn may_have_changed(&mut self) -> Result<()> {
        if self.cast.awaits_the_light() {
            return Ok(());
        }

        let agreed = self.agreed_on();
        let held = self.negotiation.held(agreed);
        let Some(offer) = offer_of(&self.cast, self.lender.as_ref(), &self.what, held) else {
            return Ok(());
        };
        let is_of_another_size = offer.size != self.negotiation.offered().size;

        if self.negotiation.takes(agreed, offer) {
            if is_of_another_size {
                self.forget_the_sheets();
            }

            self.source.offer(self.negotiation.offered().clone())?;
        }

        Ok(())
    }

    fn agreed_on(&self) -> Option<(Pixel, Colours)> {
        self.source
            .agreed()
            .map(|picture| (picture.pixel, picture.colours))
    }

    fn follows_the_light(&mut self) -> Result<()> {
        if let Some(light) = self.cast.light() {
            self.source.tells_of_the_light(looks::nits_of(&light))?;
        }

        if let Some((_, colours)) = self.negotiation.held(self.agreed_on()) {
            self.writes(colours)?;
        }

        Ok(())
    }

    fn writes(&mut self, colours: Colours) -> Result<()> {
        if let Some(light) = self.cast.light() {
            self.cast.writes(looks::writing(colours, &light))?;
        }

        Ok(())
    }

    fn memory_for(&mut self, count: usize, of: &Picture) -> Result<Vec<Memory>> {
        let mut all = Vec::new();

        for _ in 0..count {
            let (sheet, memory) = match (of.modifier, &self.lender) {
                (Some(modifier), Some(lender)) => {
                    let lent = labelled(
                        lender.lend_in(of.size, lent_depth(of.pixel), &[modifier])?,
                        of.pixel,
                    );
                    let plane = lent.planes.first().copied().unwrap_or_default();
                    let sheet = self.cast.sheet_of_the_gpu(&lent).ok_or(Error::NotThere)?;

                    let memory = Memory {
                        offset: plane.offset,
                        stride: plane.stride,
                        length: plane.stride.saturating_mul(of.size.height.unsigned_abs()),
                        fd: lent.memory,
                    };

                    (sheet, memory)
                }

                _ => {
                    let memory = in_memory(of.size, of.pixel)?;
                    let sheet = self.cast.sheet(
                        memory.fd.as_fd(),
                        of.size,
                        memory.stride.cast_signed(),
                        looks::depth_of(of.pixel),
                    );

                    (sheet, memory)
                }
            };

            self.sheets.push(sheet);
            all.push(memory);
        }

        Ok(all)
    }

    fn show_what_was_taken(&mut self) -> Result<()> {
        const PATIENCE: Duration = Duration::from_millis(250);

        if !self.source.runs() {
            return Ok(());
        }

        let was_long_ago = self.shown_at.is_none_or(|at| at.elapsed() > PATIENCE);

        if !was_long_ago && !self.source.can_show()? {
            return Ok(());
        }

        if let Some((at, shown)) = self.taken.take() {
            self.source.show(at, shown)?;
        } else if self.is_wanted_again && self.source.can_show()? {
            self.source.show_again()?;
        } else {
            return Ok(());
        }

        self.is_wanted_again = false;
        self.shown_at = Some(Instant::now());
        Ok(())
    }

    fn take_the_next(&mut self) -> Result<()> {
        let is_early = !self.pace.asks_in(Instant::now()).is_zero();

        if !self.source.runs() || self.cast.is_taking() || self.taken.is_some() || is_early {
            return Ok(());
        }

        if let Some(at) = self.source.free_one()?
            && let Some(sheet) = self.sheets.get(at)
        {
            self.cast.take(sheet)?;
            self.under_way = Some(at);
        }

        Ok(())
    }

    fn waits(&self) -> Result<bool> {
        const LOOKS_FOR_A_FREE_ONE_AFTER: Duration = Duration::from_millis(3);

        let is_idle = !self.source.runs() || self.sheets.is_empty() || self.cast.is_taking();
        let until = (!is_idle).then(|| {
            self.pace
                .asks_in(Instant::now())
                .max(LOOKS_FOR_A_FREE_ONE_AFTER)
        });
        let until = until.map(|until| Timespec {
            tv_sec: until.as_secs().cast_signed(),
            tv_nsec: until.subsec_nanos().into(),
        });
        let stdin = io::stdin();
        let fds: Vec<BorrowedFd<'_>> = [stdin.as_fd(), self.cast.waits_on()]
            .into_iter()
            .chain(self.source.waits_on())
            .collect();
        let mut polled: Vec<PollFd<'_>> = fds
            .iter()
            .map(|fd| PollFd::from_borrowed_fd(*fd, PollFlags::IN))
            .collect();

        match poll(&mut polled, until.as_ref()) {
            Ok(_) | Err(Errno::INTR) => {}

            Err(errno) => {
                return Err(Error::Waiting {
                    source: errno.into(),
                });
            }
        }

        Ok(polled[0].revents().is_empty())
    }
}

fn offer_of(
    cast: &Cast,
    lender: Option<&Lender>,
    what: &ToCast,
    held: Option<(Pixel, Colours)>,
) -> Option<Offer> {
    const AT_MOST_A_SECOND: u32 = 240;

    let size = cast.size()?;
    let written_by = |depth: Depth| {
        let mut modifiers = lender
            .and_then(|lender| lender.modifiers_of_one_plane_in(size, lent_in(depth)).ok())
            .unwrap_or_default();

        modifiers.retain(|modifier| cast.modifiers(depth).contains(modifier));
        (modifiers, cast.is_written_in_memory(depth))
    };

    Some(Offer {
        size,
        looks: looks::offered(
            &looks::wanted(cast.light().as_ref(), what, held),
            written_by,
        ),
        at_most_a_second: AT_MOST_A_SECOND,
    })
}

fn lent_in(depth: Depth) -> vde_render::Depth {
    match depth {
        Depth::Eight | Depth::EightSeeThrough => vde_render::Depth::Eight,
        Depth::Ten => vde_render::Depth::Ten,
        Depth::Half => vde_render::Depth::Half,
    }
}

fn lent_depth(pixel: Pixel) -> vde_render::Depth {
    lent_in(looks::depth_of(pixel))
}

fn labelled(lent: DmaBuf, pixel: Pixel) -> DmaBuf {
    match looks::depth_of(pixel) {
        Depth::EightSeeThrough => DmaBuf {
            format: DmaBuf::ARGB8888,
            ..lent
        },

        Depth::Eight | Depth::Ten | Depth::Half => lent,
    }
}

fn in_memory(size: Size, pixel: Pixel) -> Result<Memory> {
    let stride = size.width.saturating_mul(pixel.bytes().into());
    let length = stride.saturating_mul(size.height).unsigned_abs();

    Ok(Memory {
        fd: shared(length.into())?,
        offset: 0,
        stride: stride.unsigned_abs(),
        length,
    })
}

fn shared(length: u64) -> Result<OwnedFd> {
    let memory = memfd_create("picture", MemfdFlags::CLOEXEC)
        .map(File::from)
        .map_err(|errno| Error::NoMemory {
            source: errno.into(),
        })?;

    memory
        .set_len(length)
        .map_err(|source| Error::NoMemory { source })?;
    Ok(memory.into())
}

#[cfg(test)]
mod tests;
