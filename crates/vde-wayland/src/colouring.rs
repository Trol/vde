use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use parking_lot::Mutex;
use vde_color::{Chromaticity, Primaries};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop, protocol::wl_surface::WlSurface,
};
use wayland_protocols::wp::color_management::v1::client::{
    wp_color_management_surface_feedback_v1::{self, WpColorManagementSurfaceFeedbackV1},
    wp_color_management_surface_v1::WpColorManagementSurfaceV1,
    wp_color_manager_v1::{self, Feature, Primaries as Named, RenderIntent, WpColorManagerV1},
    wp_image_description_creator_params_v1::WpImageDescriptionCreatorParamsV1,
    wp_image_description_info_v1::{self, WpImageDescriptionInfoV1},
    wp_image_description_v1::{self, WpImageDescriptionV1},
};

use crate::{event::Event, hearing::Globals, state::State};

pub const LINEAR_LIGHT: Primaries = Primaries::BT2020;

const MILLIONTHS: f64 = 1e6;
const POWER_OF_ONE: u32 = 10_000;

#[derive(Clone, Copy, Debug)]
enum Curve {
    Named,
    PowerOfOne,
}

#[derive(Clone, Copy, Debug)]
enum Corners {
    Named,
    Numbers,
}

#[derive(Clone, Copy, Debug, Default)]
struct Offered {
    is_parametric: bool,
    curve: Option<Curve>,
    corners: Option<Corners>,
}

#[derive(Debug)]
pub(crate) struct Painted {
    surface: WpColorManagementSurfaceV1,
    linear: OnceLock<WpImageDescriptionV1>,
    is_linear: AtomicBool,
}

#[derive(Debug)]
pub(crate) struct Colouring {
    manager: WpColorManagerV1,
    feedback: WpColorManagementSurfaceFeedbackV1,
    painted: Arc<Painted>,
    offered: Offered,
    linear: Option<WpImageDescriptionV1>,
    asked: u32,
    prefers_more: bool,
}

#[derive(Debug)]
pub(crate) enum Sought {
    Linear,
    Preferred { asked: u32 },
}

#[derive(Debug, Default)]
struct Corned {
    own: Option<Primaries>,
    target: Option<Primaries>,
}

#[derive(Debug)]
pub(crate) struct Telling {
    asked: u32,
    told: Mutex<Corned>,
}

impl Painted {
    pub(crate) fn describes(&self, wants_linear: bool) {
        let linear = self.linear.get().filter(|_| wants_linear);

        if self.is_linear.swap(linear.is_some(), Ordering::Relaxed) == linear.is_some() {
            return;
        }

        match linear {
            Some(linear) => self
                .surface
                .set_image_description(linear, RenderIntent::Perceptual),

            None => self.surface.unset_image_description(),
        }
    }
}

impl Colouring {
    pub(crate) fn of(
        globals: &Globals,
        surface: &WlSurface,
        queue: &QueueHandle<State>,
    ) -> Option<Self> {
        let manager: WpColorManagerV1 = globals.bind(queue, 1..=3, ()).ok()?;
        let painted = Painted {
            surface: manager.get_surface(surface, queue, ()),
            linear: OnceLock::new(),
            is_linear: AtomicBool::new(false),
        };

        Some(Self {
            feedback: manager.get_surface_feedback(surface, queue, ()),
            painted: Arc::new(painted),
            offered: Offered::default(),
            linear: None,
            asked: 0,
            prefers_more: false,
            manager,
        })
    }

    pub(crate) fn painted(&self) -> Arc<Painted> {
        Arc::clone(&self.painted)
    }

    pub(crate) fn shows_more_than_srgb(&self) -> bool {
        self.prefers_more && self.painted.linear.get().is_some()
    }

    pub(crate) fn farewell(&self) {
        if let Some(linear) = self.painted.linear.get().or(self.linear.as_ref()) {
            linear.destroy();
        }

        self.painted.surface.destroy();
        self.feedback.destroy();
        self.manager.destroy();
    }

    fn can_be_linear(&self) -> Option<(Curve, Corners)> {
        let Offered {
            is_parametric,
            curve,
            corners,
        } = self.offered;

        curve.zip(corners).filter(|_| is_parametric)
    }

    fn makes_the_linear(&mut self, queue: &QueueHandle<State>) {
        let Some((curve, corners)) = self.can_be_linear() else {
            return;
        };
        let creator = self.manager.create_parametric_creator(queue, ());

        match curve {
            Curve::Named => creator.set_tf_named(wp_color_manager_v1::TransferFunction::ExtLinear),
            Curve::PowerOfOne => creator.set_tf_power(POWER_OF_ONE),
        }

        match corners {
            Corners::Named => creator.set_primaries_named(Named::Bt2020),

            Corners::Numbers => {
                let [(r_x, r_y), (g_x, g_y), (b_x, b_y), (w_x, w_y)] = [
                    LINEAR_LIGHT.red,
                    LINEAR_LIGHT.green,
                    LINEAR_LIGHT.blue,
                    LINEAR_LIGHT.white,
                ]
                .map(|corner| (millionths(corner.x), millionths(corner.y)));

                creator.set_primaries(r_x, r_y, g_x, g_y, b_x, b_y, w_x, w_y);
            }
        }

        self.linear = Some(creator.create(queue, Sought::Linear));
        self.asks_what_is_preferred(queue);
    }

    fn asks_what_is_preferred(&mut self, queue: &QueueHandle<State>) {
        if self.can_be_linear().is_none() {
            return;
        }

        self.asked += 1;

        let asked = self.asked;

        self.feedback
            .get_preferred_parametric(queue, Sought::Preferred { asked });
    }
}

fn millionths(value: f64) -> i32 {
    (value * MILLIONTHS).round() as i32
}

fn corners_told(told: [i32; 8]) -> Primaries {
    let corner = |at: usize| Chromaticity {
        x: f64::from(told[at]) / MILLIONTHS,
        y: f64::from(told[at + 1]) / MILLIONTHS,
    };

    Primaries {
        red: corner(0),
        green: corner(2),
        blue: corner(4),
        white: corner(6),
    }
}

impl State {
    fn is_recoloured(&mut self, change: impl FnOnce(&mut Colouring)) {
        let Some(colouring) = &mut self.colouring else {
            return;
        };
        let before = colouring.shows_more_than_srgb();

        change(colouring);

        if colouring.shows_more_than_srgb() != before {
            self.events.push(Event::Recoloured);
        }
    }
}

impl Dispatch<WpColorManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &WpColorManagerV1,
        event: wp_color_manager_v1::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let Some(colouring) = &mut state.colouring else {
            return;
        };
        let offered = &mut colouring.offered;

        match event {
            wp_color_manager_v1::Event::SupportedFeature {
                feature: WEnum::Value(feature),
            } => match feature {
                Feature::Parametric => offered.is_parametric = true,

                Feature::SetTfPower => {
                    offered.curve.get_or_insert(Curve::PowerOfOne);
                }

                Feature::SetPrimaries => {
                    offered.corners.get_or_insert(Corners::Numbers);
                }

                _ => {}
            },

            wp_color_manager_v1::Event::SupportedTfNamed {
                tf: WEnum::Value(wp_color_manager_v1::TransferFunction::ExtLinear),
            } => offered.curve = Some(Curve::Named),

            wp_color_manager_v1::Event::SupportedPrimariesNamed {
                primaries: WEnum::Value(Named::Bt2020),
            } => offered.corners = Some(Corners::Named),

            wp_color_manager_v1::Event::Done => colouring.makes_the_linear(queue),
            _ => {}
        }
    }
}

impl Dispatch<WpColorManagementSurfaceFeedbackV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &WpColorManagementSurfaceFeedbackV1,
        event: wp_color_management_surface_feedback_v1::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if matches!(
            event,
            wp_color_management_surface_feedback_v1::Event::PreferredChanged { .. }
                | wp_color_management_surface_feedback_v1::Event::PreferredChanged2 { .. }
        ) && let Some(colouring) = &mut state.colouring
        {
            colouring.asks_what_is_preferred(queue);
        }
    }
}

impl Dispatch<WpImageDescriptionV1, Sought> for State {
    fn event(
        state: &mut Self,
        described: &WpImageDescriptionV1,
        event: wp_image_description_v1::Event,
        sought: &Sought,
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let is_ready = matches!(
            event,
            wp_image_description_v1::Event::Ready { .. }
                | wp_image_description_v1::Event::Ready2 { .. }
        );

        match *sought {
            Sought::Linear if is_ready => state.is_recoloured(|colouring| {
                if let Some(linear) = colouring.linear.take() {
                    let _ = colouring.painted.linear.set(linear);
                }
            }),

            Sought::Linear => {
                if let Some(colouring) = &mut state.colouring
                    && colouring.linear.take().is_some()
                {
                    described.destroy();
                }
            }

            Sought::Preferred { asked } if is_ready => {
                let telling = Telling {
                    asked,
                    told: Mutex::default(),
                };

                described.get_information(queue, telling);
                described.destroy();
            }

            Sought::Preferred { .. } => described.destroy(),
        }
    }
}

impl Dispatch<WpImageDescriptionInfoV1, Telling> for State {
    fn event(
        state: &mut Self,
        _: &WpImageDescriptionInfoV1,
        event: wp_image_description_info_v1::Event,
        telling: &Telling,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wp_image_description_info_v1::Event::Primaries {
                r_x,
                r_y,
                g_x,
                g_y,
                b_x,
                b_y,
                w_x,
                w_y,
            } => {
                let corners = corners_told([r_x, r_y, g_x, g_y, b_x, b_y, w_x, w_y]);

                telling.told.lock().own = Some(corners);
            }

            wp_image_description_info_v1::Event::TargetPrimaries {
                r_x,
                r_y,
                g_x,
                g_y,
                b_x,
                b_y,
                w_x,
                w_y,
            } => {
                let corners = corners_told([r_x, r_y, g_x, g_y, b_x, b_y, w_x, w_y]);

                telling.told.lock().target = Some(corners);
            }

            wp_image_description_info_v1::Event::Done => {
                let Corned { own, target } = std::mem::take(&mut *telling.told.lock());

                let prefers_more = target
                    .or(own)
                    .is_some_and(|corners| corners.reaches_past_srgb());

                state.is_recoloured(|colouring| {
                    if colouring.asked == telling.asked {
                        colouring.prefers_more = prefers_more;
                    }
                });
            }

            _ => {}
        }
    }
}

delegate_noop!(State: WpColorManagementSurfaceV1);
delegate_noop!(State: WpImageDescriptionCreatorParamsV1);
