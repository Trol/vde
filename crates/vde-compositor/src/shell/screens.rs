use std::time::Duration;

use vde_color::Described;
use vde_config::{Side, Stands};
use vde_core::{Point, Rect, Scale, Size, Turn};
use vde_wm::{Beside, Stand, Standing, stood};
use wayland_protocols::xdg::xdg_output::zv1::server::zxdg_output_v1::ZxdgOutputV1;
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    backend::{ClientId, GlobalId},
    protocol::wl_output::{self, Mode, Subpixel, WlOutput},
};

use super::{Shell, heads::transform_of, manners, pacing::Beat};

const NAMED_SINCE: u32 = 4;
pub const DONE_SINCE: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub name: String,
    pub model: Option<String>,
    pub size: Size,
    pub scale: Scale,
    pub period: Duration,
    pub turned: Turn,
    pub stands: Option<Stands>,
    pub is_main: bool,
}

#[derive(Debug)]
pub struct Screen {
    pub shown: Shown,
    pub area: Rect,
    pub bound: Vec<WlOutput>,
    pub placed: Vec<ZxdgOutputV1>,
    pub beat: Option<Beat>,
    pub colours: (u64, Described),
    global: GlobalId,
}

impl Shown {
    fn standing(&self) -> Standing<'_> {
        Standing {
            name: &self.name,
            size: self.scale.covered(self.size),
            stands: match &self.stands {
                None => Stand::InTurn,
                Some(Stands::At(point)) => Stand::At(*point),

                Some(Stands::Beside(side, other)) => Stand::Beside(
                    match side {
                        Side::Left => Beside::Left,
                        Side::Right => Beside::Right,
                        Side::Above => Beside::Above,
                        Side::Below => Beside::Below,
                    },
                    other,
                ),
            },
        }
    }
}

impl Screen {
    fn place(&self) -> (String, Rect) {
        (self.shown.name.clone(), self.area)
    }

    fn is_told_to_all(&self) {
        for output in &self.bound {
            self.is_told_to(output);
        }

        for placed in &self.placed {
            manners::told(placed, self, false);
        }

        for output in &self.bound {
            if output.version() >= DONE_SINCE {
                output.done();
            }
        }
    }

    fn is_told_to(&self, output: &WlOutput) {
        let Shown {
            model,
            size,
            period,
            scale,
            turned,
            ..
        } = &self.shown;

        let native = turned.size(*size);
        let millihertz = 1_000_000_000_000_u128
            .checked_div(period.as_nanos())
            .and_then(|millihertz| i32::try_from(millihertz).ok())
            .unwrap_or_default();

        output.geometry(
            self.area.origin.x,
            self.area.origin.y,
            0,
            0,
            Subpixel::Unknown,
            String::new(),
            model.clone().unwrap_or_default(),
            transform_of(*turned),
        );
        output.mode(
            Mode::Current | Mode::Preferred,
            native.width,
            native.height,
            millihertz,
        );

        if output.version() >= DONE_SINCE {
            output.scale(scale.whole());
        }
    }
}

impl Shell {
    pub fn show_on(&mut self, mut screens: Vec<Shown>) {
        const VERSION: u32 = 4;

        for shown in &screens {
            if !self.arranged.contains(&shown.name) {
                self.arranged.push(shown.name.clone());
            }
        }

        screens.sort_by_key(|shown| {
            let place = self.arranged.iter().position(|name| *name == shown.name);

            (!shown.is_main, place)
        });

        let standing: Vec<Standing<'_>> = screens.iter().map(Shown::standing).collect();
        let areas = stood(&standing);

        let mut before = std::mem::take(&mut self.screens);

        let places_before: Vec<(String, Rect)> = before.iter().map(Screen::place).collect();

        for (shown, area) in screens.into_iter().zip(areas) {
            let known = before.iter().position(|screen| {
                (&screen.shown.name, &screen.shown.model) == (&shown.name, &shown.model)
            });

            let screen = match known {
                Some(at) => {
                    let known = before.swap_remove(at);
                    let is_told_anew = known.shown != shown || known.area != area;
                    let screen = Screen {
                        shown,
                        area,
                        ..known
                    };

                    if is_told_anew {
                        screen.is_told_to_all();
                    }

                    screen
                }

                None => Screen {
                    global: self
                        .handle
                        .create_global::<Self, WlOutput, String>(VERSION, shown.name.clone()),
                    shown,
                    area,
                    bound: Vec::new(),
                    placed: Vec::new(),
                    beat: None,
                    colours: (self.next_number(), Described::SRGB),
                },
            };

            self.screens.push(screen);
        }

        for gone in before {
            self.handle.disable_global::<Self>(gone.global.clone());
            self.gone.push((self.now, gone.global));
        }

        self.is_stale = true;
        self.settle_the_parts();

        let places_after: Vec<(String, Rect)> = self.screens.iter().map(Screen::place).collect();

        self.desktop.screens_changed(
            &borrowed(&places_before),
            &borrowed(&places_after),
            self.free_at_home(),
        );
        self.point_where_it_is();
        self.tell_windows();
        self.tell_the_heads();
        self.power_without_gone_screens();
        self.ask_for_icons();
    }

    pub(super) fn forget_the_screens_long_gone(&mut self) {
        const UNTIL_ALL_KNOW: Duration = Duration::from_secs(10);

        for (_, global) in self
            .gone
            .extract_if(.., |(since, _)| *since + UNTIL_ALL_KNOW < self.now)
        {
            self.handle.remove_global::<Self>(global);
        }
    }

    pub(super) fn screen_below(&self, area: Rect) -> Option<&Screen> {
        let middle = Point {
            x: area.origin.x.saturating_add(area.size.width / 2),
            y: area.origin.y.saturating_add(area.size.height / 2),
        };

        self.screens
            .iter()
            .find(|screen| screen.area.holds(middle))
            .or_else(|| self.screens.iter().find(|screen| screen.area.meets(&area)))
            .or(self.screens.first())
    }

    pub(super) fn screen_in_use(&self) -> Option<&Screen> {
        self.pointer()
            .and_then(|pointer| {
                self.screens
                    .iter()
                    .find(|screen| screen.area.holds(pointer.at))
            })
            .or(self.screens.first())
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

        screen.is_told_to(&output);

        if output.version() >= NAMED_SINCE {
            output.name(name.clone());
        }

        if output.version() >= DONE_SINCE {
            output.done();
        }

        for surface in shell.surfaces.values() {
            if surface.on.contains(name) && surface.raw.id().same_client_as(&output.id()) {
                surface.raw.enter(&output);
            }
        }

        screen.bound.push(output);
        shell.tell_the_pagers();
        shell.tell_the_listeners();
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

fn borrowed(places: &[(String, Rect)]) -> Vec<(&str, Rect)> {
    places
        .iter()
        .map(|(name, area)| (name.as_str(), *area))
        .collect()
}
