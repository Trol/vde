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
use vde_core::{DeviceNumber, Size};
use vde_render::Lender;
use vde_stream::{Memory, News, Offer, Picture, Source};
use vde_wayland::{Cast, CastNews, Sheet, ToCast};

use crate::error::{Error, Result};

const BYTES_OF_A_PIXEL: i32 = 4;

pub struct Film {
    cast: Cast,
    source: Source,
    lender: Option<Lender>,
    offer: Offer,
    sheets: Vec<Sheet>,
    under_way: Option<usize>,
    taken: Option<usize>,
    pace: Duration,
    shown_at: Option<Instant>,
    is_wanted_again: bool,
}

impl Film {
    pub fn of(what: &ToCast, has_the_pointer: bool) -> Result<Self> {
        let cast = Cast::of(what, has_the_pointer)?.ok_or(Error::NotThere)?;
        let lender = Lender::open(cast.device().map(DeviceNumber::of))
            .inspect_err(|error| eprintln!("vde-cast: pictures are not shared by a GPU: {error}"))
            .ok();

        let offer = offer_of(&cast, lender.as_ref()).ok_or(Error::NotThere)?;

        Ok(Self {
            source: Source::offered("vde-screen", offer.clone())?,
            cast,
            lender,
            offer,
            sheets: Vec::new(),
            under_way: None,
            taken: None,
            pace: Duration::ZERO,
            shown_at: None,
            is_wanted_again: false,
        })
    }

    pub fn runs(mut self) -> Result<()> {
        loop {
            for news in self.cast.look()? {
                match news {
                    CastNews::Sized(_) => self.may_have_changed()?,
                    CastNews::Taken => self.taken = self.under_way.take(),
                    CastNews::Failed => self.under_way = None,
                    CastNews::Over => return Ok(()),
                }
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
                let Size { width, height } = self.offer.size;
                let serial = serial.unwrap_or_default();
                let mut out = io::stdout().lock();

                writeln!(out, "{node} {serial} {width} {height}")
                    .and_then(|()| out.flush())
                    .map_err(|source| Error::NotTold { source })?;
            }

            News::Choose { modifiers, size } => {
                let lent = self
                    .lender
                    .as_ref()
                    .map(|lender| lender.lend(size, &modifiers));

                match lent {
                    Some(Ok(memory)) => self.source.settles_on(memory.modifier)?,
                    _ => self.does_without_the_gpu()?,
                }
            }

            News::Needs { count, of } => {
                self.forget_the_sheets();
                self.pace = of
                    .at_most_a_second
                    .map_or(Duration::ZERO, |count| Duration::from_secs(1) / count);

                match self.memory_for(count, &of) {
                    Ok(memory) => self.source.give(&memory)?,

                    Err(error) => {
                        eprintln!("vde-cast: pictures are not shared by the GPU: {error}");
                        self.does_without_the_gpu()?;
                    }
                }
            }

            News::Runs(true) => {
                self.under_way = None;
                self.taken = None;
                self.cast.begin_anew();
            }

            News::Runs(false) => {}
            News::Joined => self.is_wanted_again = true,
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
        self.offer.modifiers.clear();
        self.source.offer(self.offer.clone())?;
        Ok(())
    }

    fn may_have_changed(&mut self) -> Result<()> {
        if let Some(offer) = offer_of(&self.cast, self.lender.as_ref())
            && offer != self.offer
        {
            self.forget_the_sheets();
            self.offer = offer;
            self.source.offer(self.offer.clone())?;
        }

        Ok(())
    }

    fn memory_for(&mut self, count: usize, of: &Picture) -> Result<Vec<Memory>> {
        let mut all = Vec::new();

        for _ in 0..count {
            let (sheet, memory) = match (of.modifier, &self.lender) {
                (Some(modifier), Some(lender)) => {
                    let lent = lender.lend(of.size, &[modifier])?;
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
                    let stride = of.size.width.saturating_mul(BYTES_OF_A_PIXEL);
                    let length = stride.saturating_mul(of.size.height).unsigned_abs();
                    let fd = shared(length.into())?;

                    let sheet = self.cast.sheet(fd.as_fd(), of.size, stride);
                    let memory = Memory {
                        fd,
                        offset: 0,
                        stride: stride.unsigned_abs(),
                        length,
                    };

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

        if let Some(at) = self.taken.take() {
            self.source.show(at)?;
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
        let is_early = self.is_due_in().is_some_and(|due| !due.is_zero());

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

    fn is_due_in(&self) -> Option<Duration> {
        let since = self.shown_at?.elapsed();

        Some(self.pace.mul_f32(0.9).saturating_sub(since))
    }

    fn waits(&self) -> Result<bool> {
        const LOOKS_FOR_A_FREE_ONE_AFTER: Duration = Duration::from_millis(3);

        let is_idle = !self.source.runs() || self.sheets.is_empty() || self.cast.is_taking();
        let until = (!is_idle).then(|| {
            self.is_due_in()
                .unwrap_or_default()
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

fn offer_of(cast: &Cast, lender: Option<&Lender>) -> Option<Offer> {
    const AT_MOST_A_SECOND: u32 = 240;

    let size = cast.size()?;
    let mut modifiers = lender
        .and_then(|lender| lender.modifiers_of_one_plane(size).ok())
        .unwrap_or_default();

    modifiers.retain(|modifier| cast.modifiers().contains(modifier));
    Some(Offer {
        size,
        modifiers,
        at_most_a_second: AT_MOST_A_SECOND,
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
