use std::time::Duration;

use vde_color::Described;
use vde_core::{Rect, Scale, Size};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    backend::{ClientId, GlobalId},
    protocol::wl_output::{self, Mode, Subpixel, Transform, WlOutput},
};

use super::{Shell, pacing::Beat};

const NAMED_SINCE: u32 = 4;
pub const DONE_SINCE: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub name: String,
    pub model: Option<String>,
    pub size: Size,
    pub scale: Scale,
    pub period: Duration,
}

#[derive(Debug)]
pub struct Screen {
    pub shown: Shown,
    pub area: Rect,
    pub bound: Vec<WlOutput>,
    pub beat: Option<Beat>,
    pub colours: (u64, Described),
    global: GlobalId,
}

impl Shell {
    pub fn show_on(&mut self, screens: Vec<Shown>) {
        const VERSION: u32 = 4;

        let mut before = std::mem::take(&mut self.screens);
        let mut left = 0;

        for shown in screens {
            let Size { width, height } = shown.scale.covered(shown.size);
            let area = Rect::new(left, 0, width, height);
            let known = before.iter().position(|screen| screen.shown == shown);

            left = area.right();

            let screen = match known {
                Some(at) => Screen {
                    area,
                    ..before.swap_remove(at)
                },

                None => Screen {
                    global: self
                        .handle
                        .create_global::<Self, WlOutput, String>(VERSION, shown.name.clone()),
                    shown,
                    area,
                    bound: Vec::new(),
                    beat: None,
                    colours: (self.next_number(), Described::SRGB),
                },
            };

            self.screens.push(screen);
        }

        for gone in before {
            self.handle.remove_global::<Self>(gone.global);
        }

        self.is_stale = true;
        self.settle_the_parts();

        let areas: Vec<Rect> = self.screens.iter().map(|screen| screen.area).collect();

        self.desktop.bring_within(&areas, self.free_at_home());
        self.tell_windows();
    }

    pub fn area_of(&self, screen: &str) -> Option<Rect> {
        self.screens
            .iter()
            .find(|known| known.shown.name == screen)
            .map(|known| known.area)
    }
}

impl GlobalDispatch<WlOutput, String> for Shell {
    fn bind(
        shell: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlOutput>,
        name: &String,
        data: &mut DataInit<'_, Self>,
    ) {
        let output = data.init(new, name.clone());
        let Some(screen) = shell
            .screens
            .iter_mut()
            .find(|screen| screen.shown.name == *name)
        else {
            return;
        };

        let Shown {
            model,
            size,
            period,
            scale,
            ..
        } = &screen.shown;
        let millihertz = 1_000_000_000_000_u128
            .checked_div(period.as_nanos())
            .and_then(|millihertz| i32::try_from(millihertz).ok())
            .unwrap_or_default();

        output.geometry(
            screen.area.origin.x,
            screen.area.origin.y,
            0,
            0,
            Subpixel::Unknown,
            String::new(),
            model.clone().unwrap_or_default(),
            Transform::Normal,
        );
        output.mode(
            Mode::Current | Mode::Preferred,
            size.width,
            size.height,
            millihertz,
        );

        if output.version() >= NAMED_SINCE {
            output.name(name.clone());
        }

        if output.version() >= DONE_SINCE {
            output.scale(scale.whole());
            output.done();
        }

        for surface in shell.surfaces.values() {
            if surface.on.contains(name) && surface.raw.id().same_client_as(&output.id()) {
                surface.raw.enter(&output);
            }
        }

        screen.bound.push(output);
    }
}

impl Dispatch<WlOutput, String> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: wl_output::Request,
        _: &String,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, output: &WlOutput, _: &String) {
        for screen in &mut shell.screens {
            screen.bound.retain(|bound| bound != output);
        }
    }
}
