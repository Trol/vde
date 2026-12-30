use std::{
    os::fd::{AsFd, BorrowedFd},
    path::Path,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
};
use vde_core::{DeviceNumber, Rect, Size};
use vde_render::{Filmer, Sheet, Studio};
use vde_wayland::{Cast, CastNews, Sheet as Lent, ToCast};

use crate::{
    door::Door,
    error::{Error, Result},
    writer::Writer,
};

const AT_MOST_A_SECOND: u32 = 60;
const SHEETS: usize = 3;
const STILL_FOR: Duration = Duration::from_secs(1);

pub struct Camera {
    cast: Cast,
    studio: Studio,
    door: Door,
    part: Option<Rect>,
    filmer: Filmer,
    sheets: Vec<(Lent, Sheet)>,
    under_way: Option<usize>,
    last: Option<usize>,
    taken_at: Option<Instant>,
    filmed_at: Option<Instant>,
    begun_at: Option<Instant>,
    pictures: u32,
}

impl Camera {
    pub fn before(what: &ToCast, part: Option<Rect>, has_the_pointer: bool) -> Result<Self> {
        let door = Door::open()?;
        let cast = Cast::of(what, has_the_pointer)?.ok_or(Error::NotThere)?;
        let studio = Studio::open(cast.device().map(DeviceNumber::of))?;
        let size = cast.size().ok_or(Error::NotThere)?;

        let filmer = studio.filmer(size, part.unwrap_or(whole(size)), AT_MOST_A_SECOND)?;
        let mut camera = Self {
            cast,
            studio,
            door,
            part,
            filmer,
            sheets: Vec::new(),
            under_way: None,
            last: None,
            taken_at: None,
            filmed_at: None,
            begun_at: None,
            pictures: 0,
        };

        camera.lay_the_sheets(size)?;
        Ok(camera)
    }

    pub fn films(mut self, path: &Path) -> Result<()> {
        let writer = Writer::begin(path, self.filmer.size(), self.filmer.head())?;
        let went = self.runs(&writer);
        let lasted = self.time_of(Instant::now());
        let written = writer.ends(lasted);

        if self.pictures == 0 {
            let _ = std::fs::remove_file(path);

            return went.and(Err(Error::NothingSeen));
        }

        went.and(written)
    }

    fn runs(&mut self, writer: &Writer) -> Result<()> {
        loop {
            let mut taken = None;

            for news in self.cast.look()? {
                match news {
                    CastNews::Taken => taken = self.under_way.take(),
                    CastNews::Failed => self.under_way = None,
                    CastNews::Over => return Ok(()),

                    CastNews::Sized(size) => {
                        self.last = None;
                        self.under_way = None;
                        taken = None;
                        self.filmer
                            .looks_at(size, self.part.unwrap_or(whole(size)))
                            .map_err(vde_render::Error::from)?;
                        self.lay_the_sheets(size)?;
                    }
                }
            }

            if let Some(at) = taken {
                let now = Instant::now();

                self.last = Some(at);
                self.taken_at = Some(now);
                self.begun_at.get_or_insert(now);
            }

            self.take_the_next()?;

            if let Some(at) = taken.or_else(|| self.last.filter(|_| self.is_still())) {
                self.film(at, writer)?;
            }

            if self.is_ended()? {
                return Ok(());
            }
        }
    }

    fn lay_the_sheets(&mut self, size: Size) -> Result<()> {
        self.sheets.clear();

        for _ in 0..SHEETS {
            let memory = self.studio.lend(size, self.cast.modifiers())?;
            let lent = self.cast.sheet_of_the_gpu(&memory).ok_or(Error::NoSheet)?;
            let seen = self
                .filmer
                .sheet(&memory)
                .map_err(vde_render::Error::from)?;

            self.sheets.push((lent, seen));
        }

        Ok(())
    }

    fn take_the_next(&mut self) -> Result<()> {
        if self.under_way.is_some() || self.cast.is_taking() || !self.is_due_in().is_zero() {
            return Ok(());
        }

        let free = (0..self.sheets.len()).find(|at| Some(*at) != self.last);

        if let Some(at) = free {
            self.cast.take(&self.sheets[at].0)?;
            self.under_way = Some(at);
        }

        Ok(())
    }

    fn film(&mut self, at: usize, writer: &Writer) -> Result<()> {
        let when = self.time_of(Instant::now());
        let coded = self
            .filmer
            .film(&self.sheets[at].1, false)
            .map_err(vde_render::Error::from)?;

        writer.picture(coded.to_vec(), when, self.pictures == 0)?;
        self.filmed_at = Some(Instant::now());
        self.pictures += 1;
        Ok(())
    }

    fn time_of(&self, now: Instant) -> Duration {
        self.begun_at
            .map_or(Duration::ZERO, |begun| now.duration_since(begun))
    }

    fn is_due_in(&self) -> Duration {
        const A_LITTLE_EARLY: f32 = 0.9;

        let pace = Duration::from_secs(1) / AT_MOST_A_SECOND;

        self.taken_at.map_or(Duration::ZERO, |at| {
            pace.mul_f32(A_LITTLE_EARLY).saturating_sub(at.elapsed())
        })
    }

    fn is_still(&self) -> bool {
        self.filmed_at.is_some_and(|at| at.elapsed() >= STILL_FOR)
    }

    fn is_ended(&self) -> Result<bool> {
        let until = if self.under_way.is_some() {
            self.filmed_at
                .map_or(STILL_FOR, |at| STILL_FOR.saturating_sub(at.elapsed()))
        } else {
            self.is_due_in()
        };
        let until = Timespec {
            tv_sec: until.as_secs().cast_signed(),
            tv_nsec: until.subsec_nanos().into(),
        };
        let fds: [BorrowedFd<'_>; 2] = [self.door.as_fd(), self.cast.waits_on()];
        let mut polled = fds.map(|fd| PollFd::from_borrowed_fd(fd, PollFlags::IN));

        match poll(&mut polled, Some(&until)) {
            Ok(_) | Err(Errno::INTR) => Ok(!polled[0].revents().is_empty()),

            Err(errno) => Err(Error::Waiting {
                source: errno.into(),
            }),
        }
    }
}

const fn whole(size: Size) -> Rect {
    Rect::new(0, 0, size.width, size.height)
}
