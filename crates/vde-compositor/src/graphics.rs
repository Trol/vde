use std::{
    collections::{HashMap, hash_map::Entry},
    path::Path,
    time::Duration,
};

use vde_core::{Point, Rect, Rgba, Size};
use vde_kms::Card;
use vde_render::{Image, Picture, Renderer, Scene};
use vde_seat::{Control, DeviceId, Taken};

use crate::{
    arrow,
    error::{Error, Result},
    monitor::Monitor,
    shell::{Attached, Look, Placed, Pointer, Shell, SurfaceId},
};

struct Kept {
    picture: Picture,
    size: Size,
    has_alpha: bool,
}

pub struct Graphics {
    pub id: DeviceId,
    pub card: Card,
    pub monitors: Vec<Monitor>,
    renderer: Renderer,
    kept: HashMap<SurfaceId, Kept>,
    arrow: Picture,
    is_ours: bool,
}

impl Graphics {
    pub fn open(control: &Control, path: &Path, ground: Rgba) -> Result<Self> {
        let taken = control.take(path)?;
        let id = taken.id;

        Self::over(taken, path, ground).inspect_err(|_| {
            if let Err(error) = control.let_go(id) {
                tracing::warn!(
                    error = &error as &dyn std::error::Error,
                    "a graphics card was not let go"
                );
            }
        })
    }

    pub fn was_given_up(&mut self) {
        self.is_ours = false;

        for monitor in &mut self.monitors {
            monitor.was_taken_away();
        }
    }

    pub fn came_back(&mut self) -> Result<()> {
        self.was_given_up();
        self.clear()
    }

    pub fn next_start(&mut self, now: Duration) -> Option<Duration> {
        if !self.is_ours {
            return None;
        }

        self.monitors
            .iter_mut()
            .filter_map(|monitor| monitor.rhythm.starts(now))
            .min()
    }

    pub fn has_changed(&mut self) {
        for monitor in &mut self.monitors {
            monitor.rhythm.has_changed();
        }
    }

    pub fn keep(&mut self, surface: SurfaceId, attached: &Attached) -> Result<()> {
        let buffer = &attached.buffer;
        let is_alike = self
            .kept
            .get(&surface)
            .is_some_and(|kept| (kept.size, kept.has_alpha) == (buffer.size, buffer.has_alpha));

        if !is_alike {
            self.kept.remove(&surface);
        }

        let kept = match self.kept.entry(surface) {
            Entry::Occupied(kept) => kept.into_mut(),

            Entry::Vacant(free) => free.insert(Kept {
                picture: self.renderer.picture(buffer.size, buffer.has_alpha)?,
                size: buffer.size,
                has_alpha: buffer.has_alpha,
            }),
        };

        Ok(kept
            .picture
            .fill(buffer.stride, |bytes| buffer.read(bytes))?)
    }

    pub fn forget(&mut self, surface: SurfaceId) {
        self.kept.remove(&surface);
    }

    pub fn draw(&mut self, shell: &mut Shell, now: Duration) -> Result<()> {
        if !self.is_ours {
            return Ok(());
        }

        let before = self.monitors.len();
        let mut kept = Vec::new();

        for mut monitor in std::mem::take(&mut self.monitors) {
            let is_due = monitor
                .rhythm
                .starts(now)
                .is_some_and(|starts| starts <= now);

            let drawn = if is_due {
                let scene = self.scene_on(&monitor, shell);

                monitor.wait_with(shell.callbacks());
                monitor.draw(&scene, now)
            } else {
                Ok(())
            };

            match drawn {
                Ok(()) => kept.push(monitor),

                Err(Error::Kms(error)) if error.is_for_want_of_the_screen() => {
                    self.is_ours = false;
                    kept.push(monitor);
                }

                Err(Error::Kms(error)) => tracing::warn!(
                    screen = monitor.output().connector.name,
                    error = &error as &dyn std::error::Error,
                    "a screen goes dark"
                ),

                Err(error) => return Err(error),
            }
        }

        self.monitors = kept;

        if !self.is_ours {
            self.was_given_up();
        } else if self.monitors.len() < before {
            self.clear()?;
        }

        Ok(())
    }

    pub fn hear_flips(&mut self) -> Result<()> {
        for flip in self.card.flips()? {
            for monitor in &mut self.monitors {
                if monitor.crtc() == flip.crtc {
                    monitor.was_shown(flip.at);
                }
            }
        }

        Ok(())
    }

    fn scene_on(&self, monitor: &Monitor, shell: &Shell) -> Scene {
        let mut scene = monitor.ground();
        let screen = shell.area_of(monitor.name()).unwrap_or_default();
        let mut show = |origin: Point, size, picture: &Picture| {
            scene.image(Image {
                area: Rect {
                    origin: Point {
                        x: origin.x.saturating_sub(screen.origin.x),
                        y: origin.y.saturating_sub(screen.origin.y),
                    },
                    size,
                },
                picture: picture.clone(),
            });
        };

        for Placed { surface, area } in shell.placed() {
            if let Some(kept) = self.kept.get(&surface) {
                show(area.origin, area.size, &kept.picture);
            }
        }

        if let Some(Pointer { at, look }) = shell.pointer() {
            let beside = |tip: Point| Point {
                x: at.x.saturating_sub(tip.x),
                y: at.y.saturating_sub(tip.y),
            };

            match look {
                Look::Nothing => {}
                Look::Arrow => show(beside(arrow::TIP), arrow::SIZE, &self.arrow),

                Look::Surface { surface, tip } => {
                    if let Some((kept, size)) = self.kept.get(&surface).zip(shell.size_of(surface))
                    {
                        show(beside(tip), size, &kept.picture);
                    }
                }
            }
        }

        scene
    }

    fn clear(&mut self) -> Result<()> {
        let outputs: Vec<_> = self.monitors.iter().map(Monitor::output).collect();

        match self.card.clear_for(&outputs) {
            Ok(()) => self.is_ours = true,
            Err(error) if error.is_for_want_of_the_screen() => self.was_given_up(),
            Err(error) => return Err(error.into()),
        }

        Ok(())
    }

    fn over(taken: Taken, path: &Path, ground: Rgba) -> Result<Self> {
        let card = Card::given(path, taken.fd);
        let outputs = card.outputs()?;
        let renderer = Renderer::open(Some(card.number()?))?;
        let mut monitors = Vec::new();

        tracing::info!(
            card = %path.display(),
            adapter = renderer.adapter().name,
            "a graphics card is taken"
        );

        for output in outputs {
            let name = output.connector.name.clone();

            match Monitor::on(output, &renderer, ground) {
                Ok(monitor) => {
                    tracing::info!(screen = name, "a screen is found");
                    monitors.push(monitor);
                }

                Err(error) => tracing::warn!(
                    screen = name,
                    error = &error as &dyn std::error::Error,
                    "a screen stays dark"
                ),
            }
        }

        let arrow = renderer.picture(arrow::SIZE, true)?;

        arrow.fill(arrow::SIZE.width as u32 * 4, |pixels| {
            arrow::drawn(pixels);
            Ok(())
        })?;

        let mut graphics = Self {
            id: taken.id,
            card,
            monitors,
            arrow,
            renderer,
            kept: HashMap::new(),
            is_ours: false,
        };

        if taken.is_active {
            graphics.came_back()?;
        }

        Ok(graphics)
    }
}
