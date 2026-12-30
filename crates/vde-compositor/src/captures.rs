use std::{
    collections::HashMap,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    rc::Rc,
    time::Duration,
};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use vde_color::Display;
use vde_core::Size;
use vde_render::{Canvas, Half, Paper, Renderer, Scene};

use crate::{
    error::Result,
    shell::{Buffer, Capture},
};

const MOST_IDLE: usize = 2;

struct Easel {
    canvas: Canvas,
    size: Size,
    reads_back: bool,
}

struct Taking {
    capture: Capture,
    easel: Easel,
    done: Option<OwnedFd>,
}

#[derive(Default)]
pub struct Captures {
    idle: Vec<Easel>,
    papers: HashMap<u64, Rc<Paper>>,
    taking: Vec<Taking>,
}

impl Captures {
    pub fn take(&mut self, capture: Capture, scene: &Scene, renderer: &Renderer) {
        match self.begun(&capture, scene, renderer) {
            Ok((easel, done)) => self.taking.push(Taking {
                capture,
                easel,
                done,
            }),

            Err(error) => {
                tracing::debug!(
                    error = &error as &dyn std::error::Error,
                    "a picture of the screen was not taken"
                );
                capture.has_failed();
            }
        }
    }

    pub fn forget(&mut self, drawn: u64) {
        self.papers.remove(&drawn);
    }

    pub fn drawing(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        self.taking
            .iter()
            .filter_map(|taking| taking.done.as_ref().map(AsFd::as_fd))
    }

    pub fn hand_over(&mut self, now: Duration) {
        let done = self
            .taking
            .extract_if(.., |taking| taking.done.as_ref().is_none_or(is_reached));

        for Taking {
            capture, mut easel, ..
        } in done
        {
            let written = match &capture.buffer {
                Buffer::Drawn(_) => true,
                Buffer::Written(buffer) => matches!(
                    easel
                        .canvas
                        .read()
                        .map(|read| read.map(|read| buffer.write(read))),
                    Ok(Some(Ok(())))
                ),
            };

            if written {
                capture.was_taken(now);
            } else {
                capture.has_failed();
            }

            if self.idle.len() == MOST_IDLE {
                self.idle.remove(0);
            }

            self.idle.push(easel);
        }
    }

    fn begun(
        &mut self,
        capture: &Capture,
        scene: &Scene,
        renderer: &Renderer,
    ) -> Result<(Easel, Option<OwnedFd>)> {
        let size = capture.view.area.size;
        let reads_back = matches!(capture.buffer, Buffer::Written(_));

        let mut easel = self.easel(size, reads_back, renderer)?;

        let done = match &capture.buffer {
            Buffer::Written(_) => easel.canvas.draw(scene, Half::First)?,

            Buffer::Drawn(drawn) => {
                let paper = match self.papers.get(&drawn.number) {
                    Some(paper) => Rc::clone(paper),

                    None => {
                        let paper = renderer.paper(&drawn.memory)?;

                        self.papers.insert(drawn.number, Rc::clone(&paper));
                        paper
                    }
                };

                easel.canvas.draw_onto(scene, &paper)?
            }
        };

        Ok((easel, done))
    }

    fn easel(&mut self, size: Size, reads_back: bool, renderer: &Renderer) -> Result<Easel> {
        let known = self
            .idle
            .iter()
            .position(|easel| (easel.size, easel.reads_back) == (size, reads_back));

        if let Some(at) = known {
            return Ok(self.idle.swap_remove(at));
        }

        let mut canvas = renderer.canvas(size, &renderer.modifiers(size)?, &Display::SRGB)?;

        if reads_back {
            canvas.reads_back()?;
        }

        Ok(Easel {
            canvas,
            size,
            reads_back,
        })
    }
}

fn is_reached(fence: &OwnedFd) -> bool {
    let mut polled = [PollFd::from_borrowed_fd(fence.as_fd(), PollFlags::IN)];

    poll(&mut polled, Some(&Timespec::default())) != Ok(0)
}
