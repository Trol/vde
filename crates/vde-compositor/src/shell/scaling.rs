use std::{collections::HashMap, mem};

use vde_core::{Rect, Scale, Size};
use wayland_protocols::wp::{
    fractional_scale::v1::server::{
        wp_fractional_scale_manager_v1::{self, WpFractionalScaleManagerV1},
        wp_fractional_scale_v1::{self, WpFractionalScaleV1},
    },
    viewporter::server::{
        wp_viewport::{self, WpViewport},
        wp_viewporter::{self, WpViewporter},
    },
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource, backend::ClientId};

use super::{
    Placed, Shell,
    seat::{Look, Pointer},
    surface::SurfaceId,
};

const WHOLE_SCALES_SINCE: u32 = 6;

impl Shell {
    pub(super) fn tell_where(&mut self) {
        let placed = self.placed();

        let hidden = self.where_hidden_input_popups_will_be(&placed);
        let mut areas: HashMap<SurfaceId, Rect> = placed
            .into_iter()
            .map(|Placed { surface, area, .. }| (surface, area))
            .collect();

        for (surface, area) in hidden {
            areas.entry(surface).or_insert(area);
        }

        if let Some((surface, below)) = self.where_the_look_lies() {
            areas.insert(surface, below);
        }

        let known: Vec<SurfaceId> = self.surfaces.keys().copied().collect();

        for surface in known {
            let area = areas.get(&surface).copied().unwrap_or_default();

            self.tell_screens_of(surface, area);
        }
    }

    fn where_the_look_lies(&self) -> Option<(SurfaceId, Rect)> {
        let Pointer {
            at,
            look: Look::Surface { surface, .. },
            ..
        } = self.pointer()?
        else {
            return None;
        };
        let below = Rect {
            origin: at,
            size: Size {
                width: 1,
                height: 1,
            },
        };

        Some((surface, below))
    }

    pub(super) fn takes_the_look(&mut self, look: Look) {
        let former = mem::replace(&mut self.seat.look, look);
        let lies = self.where_the_look_lies();

        for look in [former, look] {
            if let Look::Surface { surface, .. } = look {
                let area = lies
                    .filter(|(lying, _)| *lying == surface)
                    .map(|(_, area)| area)
                    .unwrap_or_default();

                self.tell_screens_of(surface, area);
            }
        }

        self.tell_the_preferred_colours();
        self.has_the_pointer_moved = true;
    }

    pub(super) fn tell_likely_scale(&mut self, id: SurfaceId) {
        let is_told = |id| {
            self.surfaces
                .get(&id)
                .and_then(|surface| surface.told_scale)
        };

        if is_told(id).is_some() {
            return;
        }

        let window = self
            .window_of(id)
            .and_then(|window| self.toplevels.get(&window))
            .and_then(|toplevel| is_told(toplevel.surface));
        let part = self.scale_of_a_part(self.root_of(id));
        let home = self.screens.first().map(|screen| screen.shown.scale);

        self.tell_scale(id, window.or(part).or(home).unwrap_or(Scale::ONE));
    }

    fn tell_screens_of(&mut self, id: SurfaceId, area: Rect) {
        let Some(surface) = self.surfaces.get_mut(&id) else {
            return;
        };
        let mut densest = None;

        for screen in &self.screens {
            let name = &screen.shown.name;
            let was_on = surface.on.contains(name);
            let is_on = screen.area.meets(&area);
            let bound = screen
                .bound
                .iter()
                .filter(|output| output.id().same_client_as(&surface.raw.id()));

            if is_on {
                densest = densest.max(Some(screen.shown.scale));
            }

            if is_on && !was_on {
                bound.for_each(|output| surface.raw.enter(output));
                surface.on.push(name.clone());
            } else if was_on && !is_on {
                bound.for_each(|output| surface.raw.leave(output));
                surface.on.retain(|known| known != name);
            }
        }

        surface
            .on
            .retain(|name| self.screens.iter().any(|screen| screen.shown.name == *name));

        if let Some(scale) = densest {
            self.tell_scale(id, scale);
        }
    }

    fn tell_scale(&mut self, id: SurfaceId, scale: Scale) {
        let Some(surface) = self.surfaces.get_mut(&id) else {
            return;
        };
        let scale = if self.x11.is_of_the_server(&surface.raw) {
            Scale::ONE
        } else {
            scale
        };

        if surface.told_scale.replace(scale) == Some(scale) {
            return;
        }

        if let Some(scaled) = &surface.scaled {
            scaled.preferred_scale(scale.parts());
        }

        if surface.raw.version() >= WHOLE_SCALES_SINCE {
            surface.raw.preferred_buffer_scale(scale.whole());
        }
    }
}

impl Dispatch<WpViewporter, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpViewporter,
        request: wp_viewporter::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let wp_viewporter::Request::GetViewport { id, surface } = request else {
            return;
        };
        let Some(&known) = surface.data::<SurfaceId>() else {
            return;
        };

        let made = data.init(id, known);

        if let Some(surface) = shell.surfaces.get_mut(&known) {
            if surface.viewport.is_some() {
                raw.post_error(
                    wp_viewporter::Error::ViewportExists,
                    "the surface is cut and scaled already",
                );
            } else {
                surface.viewport = Some(made);
            }
        }
    }
}

impl Dispatch<WpViewport, SurfaceId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpViewport,
        request: wp_viewport::Request,
        id: &SurfaceId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        const UNSET: f64 = -1.0;

        if matches!(request, wp_viewport::Request::Destroy) {
            return;
        }

        let Some(surface) = shell.surfaces.get_mut(id) else {
            raw.post_error(wp_viewport::Error::NoSurface, "the surface is gone");
            return;
        };
        let is_sound = match request {
            wp_viewport::Request::SetSource {
                x,
                y,
                width,
                height,
            } => {
                let source = [x, y, width, height];
                let is_unset = source
                    .iter()
                    .all(|value| value.to_bits() == UNSET.to_bits());

                surface.pending.source = Some((!is_unset).then_some(source));
                is_unset || x >= 0.0 && y >= 0.0 && width > 0.0 && height > 0.0
            }

            wp_viewport::Request::SetDestination { width, height } => {
                let is_unset = (width, height) == (-1, -1);

                surface.pending.destination = Some((!is_unset).then_some(Size { width, height }));
                is_unset || width > 0 && height > 0
            }

            _ => true,
        };

        if !is_sound {
            raw.post_error(
                wp_viewport::Error::BadValue,
                "a picture is not cut or scaled to nothing",
            );
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &WpViewport, id: &SurfaceId) {
        if let Some(surface) = shell.surfaces.get_mut(id)
            && surface.viewport.as_ref() == Some(raw)
        {
            surface.viewport = None;
            surface.pending.source = Some(None);
            surface.pending.destination = Some(None);
        }
    }
}

impl Dispatch<WpFractionalScaleManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpFractionalScaleManagerV1,
        request: wp_fractional_scale_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let wp_fractional_scale_manager_v1::Request::GetFractionalScale { id, surface } = request
        else {
            return;
        };
        let Some(&known) = surface.data::<SurfaceId>() else {
            return;
        };

        let made = data.init(id, known);
        let Some(surface) = shell.surfaces.get_mut(&known) else {
            return;
        };

        if surface.scaled.is_some() {
            raw.post_error(
                wp_fractional_scale_manager_v1::Error::FractionalScaleExists,
                "the surface is told its scale already",
            );
            return;
        }

        if let Some(scale) = surface.told_scale {
            made.preferred_scale(scale.parts());
        }

        surface.scaled = Some(made);
        shell.tell_likely_scale(known);
    }
}

impl Dispatch<WpFractionalScaleV1, SurfaceId> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WpFractionalScaleV1,
        _: wp_fractional_scale_v1::Request,
        _: &SurfaceId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &WpFractionalScaleV1, id: &SurfaceId) {
        if let Some(surface) = shell.surfaces.get_mut(id)
            && surface.scaled.as_ref() == Some(raw)
        {
            surface.scaled = None;
        }
    }
}
