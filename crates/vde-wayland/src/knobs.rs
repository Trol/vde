use vde_protocol::client::{
    vde_knobs_v1::{self, VdeKnobsV1},
    vde_shell_v1::VdeShellV1,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{
    Error, Result,
    hearing::{Offers, Queue},
    summons::Reached,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    Louder,
    Quieter,
    Silent,
    Microphone,
    Brighter,
    Darker,
    PlayOrPause,
    Stop,
    Next,
    Previous,
    Picture,
    PictureOfTheScreen,
    PictureOfTheWindow,
    Film,
}

#[derive(Debug)]
pub struct Knobs {
    queue: Queue<Turned>,
    turned: Turned,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Struck {
    Knob { knob: Knob, is_pressed: bool },
    Begin { command: String },
    Button { place: usize, screen: String },
}

#[derive(Debug, Default)]
struct Turned(Vec<Struck>);

impl Knob {
    const fn of(knob: vde_knobs_v1::Knob) -> Option<Self> {
        Some(match knob {
            vde_knobs_v1::Knob::Louder => Self::Louder,
            vde_knobs_v1::Knob::Quieter => Self::Quieter,
            vde_knobs_v1::Knob::Silent => Self::Silent,
            vde_knobs_v1::Knob::Microphone => Self::Microphone,
            vde_knobs_v1::Knob::Brighter => Self::Brighter,
            vde_knobs_v1::Knob::Darker => Self::Darker,
            vde_knobs_v1::Knob::PlayOrPause => Self::PlayOrPause,
            vde_knobs_v1::Knob::Stop => Self::Stop,
            vde_knobs_v1::Knob::Next => Self::Next,
            vde_knobs_v1::Knob::Previous => Self::Previous,
            vde_knobs_v1::Knob::Picture => Self::Picture,
            vde_knobs_v1::Knob::PictureOfTheScreen => Self::PictureOfTheScreen,
            vde_knobs_v1::Knob::PictureOfTheWindow => Self::PictureOfTheWindow,
            vde_knobs_v1::Knob::Film => Self::Film,
            _ => return None,
        })
    }
}

impl Knobs {
    pub fn watched() -> Result<Self> {
        let Reached { queue, shell, .. } = Reached::new()?;

        shell.get_knobs(&queue.handle(), ());
        shell.destroy();

        Ok(Self {
            queue,
            turned: Turned::default(),
        })
    }

    pub fn wait(&mut self) -> Result<Vec<Struck>> {
        while self.turned.0.is_empty() {
            self.queue
                .hear(&mut self.turned)
                .map_err(|source| Error::NotUnderstood {
                    source: Box::new(source),
                })?;
        }

        Ok(std::mem::take(&mut self.turned.0))
    }
}

impl Dispatch<WlRegistry, Offers> for Turned {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &Offers,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Turned: VdeShellV1);

impl Dispatch<VdeKnobsV1, ()> for Turned {
    fn event(
        turned: &mut Self,
        _: &VdeKnobsV1,
        event: vde_knobs_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let (knob, is_pressed) = match event {
            vde_knobs_v1::Event::Pressed { knob } => (knob, true),
            vde_knobs_v1::Event::Released { knob } => (knob, false),

            vde_knobs_v1::Event::Begin { command } => {
                turned.0.push(Struck::Begin { command });
                return;
            }

            vde_knobs_v1::Event::Strike { place, screen } => {
                turned.0.push(Struck::Button {
                    place: place as usize,
                    screen,
                });
                return;
            }

            _ => return,
        };

        if let WEnum::Value(knob) = knob
            && let Some(knob) = Knob::of(knob)
        {
            turned.0.push(Struck::Knob { knob, is_pressed });
        }
    }
}
