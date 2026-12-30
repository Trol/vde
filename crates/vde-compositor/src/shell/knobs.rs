use vde_input::Knob;
use vde_protocol::server::vde_knobs_v1::{self, VdeKnobsV1};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource, backend::ClientId};

use super::Shell;

impl Shell {
    pub fn begin_a_program(&self, command: &str) {
        if let Some(raw) = &self.knobs {
            raw.begin(command.to_owned());
        }
    }

    pub fn strike_a_button(&self, place: usize) {
        if let Some(raw) = &self.knobs {
            let screen = self
                .screen_in_use()
                .map_or_else(String::new, |screen| screen.shown.name.clone());

            raw.strike(place as u32, screen);
        }
    }

    pub fn is_turned(&mut self, knob: Knob, is_pressed: bool) -> bool {
        if knob.takes_a_picture() && self.is_locked() {
            return false;
        }

        let Some(raw) = &self.knobs else {
            return false;
        };
        let knob = match knob {
            Knob::Louder => vde_knobs_v1::Knob::Louder,
            Knob::Quieter => vde_knobs_v1::Knob::Quieter,
            Knob::Silent => vde_knobs_v1::Knob::Silent,
            Knob::Microphone => vde_knobs_v1::Knob::Microphone,
            Knob::Brighter => vde_knobs_v1::Knob::Brighter,
            Knob::Darker => vde_knobs_v1::Knob::Darker,
            Knob::PlayOrPause => vde_knobs_v1::Knob::PlayOrPause,
            Knob::Stop => vde_knobs_v1::Knob::Stop,
            Knob::Next => vde_knobs_v1::Knob::Next,
            Knob::Previous => vde_knobs_v1::Knob::Previous,
            Knob::Picture => vde_knobs_v1::Knob::Picture,
            Knob::PictureOfTheScreen => vde_knobs_v1::Knob::PictureOfTheScreen,
            Knob::PictureOfTheWindow => vde_knobs_v1::Knob::PictureOfTheWindow,
            Knob::Film => vde_knobs_v1::Knob::Film,
        };

        if is_pressed {
            raw.pressed(knob);
        } else {
            raw.released(knob);
        }

        true
    }
}

impl Dispatch<VdeKnobsV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &VdeKnobsV1,
        _: <VdeKnobsV1 as Resource>::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeKnobsV1, (): &()) {
        shell.knobs.take_if(|known| *known == *raw);
    }
}
