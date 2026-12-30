use std::{path::Path, time::Duration};

use vde_core::Rgba;
use vde_kms::Card;
use vde_render::Renderer;
use vde_seat::{Control, DeviceId, Taken};

use crate::{
    error::{Error, Result},
    monitor::Monitor,
};

pub struct Graphics {
    pub id: DeviceId,
    pub card: Card,
    pub monitors: Vec<Monitor>,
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

    pub fn draw(&mut self, now: Duration) -> Result<()> {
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

            match if is_due { monitor.draw(now) } else { Ok(()) } {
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

        let mut graphics = Self {
            id: taken.id,
            card,
            monitors,
            is_ours: false,
        };

        if taken.is_active {
            graphics.came_back()?;
        }

        Ok(graphics)
    }
}
