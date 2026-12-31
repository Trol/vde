use vde_color::{Alpha, Range};
use wayland_protocols::wp::color_representation::v1::server::{
    wp_color_representation_manager_v1::{self, WpColorRepresentationManagerV1},
    wp_color_representation_surface_v1::{
        self, AlphaMode, Coefficients, Range as Ranged, WpColorRepresentationSurfaceV1,
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    backend::ClientId,
};

use super::{Shell, offering::Audience, surface::SurfaceId};

const ALPHAS: [(AlphaMode, Alpha); 3] = [
    (AlphaMode::PremultipliedElectrical, Alpha::Electrical),
    (AlphaMode::PremultipliedOptical, Alpha::Optical),
    (AlphaMode::Straight, Alpha::Straight),
];
const RANGES: [(Ranged, Range); 2] = [
    (Ranged::Full, Range::Full),
    (Ranged::Limited, Range::Limited),
];

impl GlobalDispatch<WpColorRepresentationManagerV1, Audience> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WpColorRepresentationManagerV1>,
        _: &Audience,
        data: &mut DataInit<'_, Self>,
    ) {
        let raw = data.init(new, ());

        for (mode, _) in ALPHAS {
            raw.supported_alpha_mode(mode);
        }

        for (range, _) in RANGES {
            raw.supported_coefficients_and_ranges(Coefficients::Identity, range);
        }

        raw.done();
    }

    fn can_view(client: Client, audience: &Audience) -> bool {
        audience.holds(&client)
    }
}

impl Dispatch<WpColorRepresentationManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        manager: &WpColorRepresentationManagerV1,
        request: wp_color_representation_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let wp_color_representation_manager_v1::Request::GetSurface { id, surface } = request
        else {
            return;
        };
        let Some(&known) = surface.data::<SurfaceId>() else {
            return;
        };

        let made = data.init(id, known);

        if let Some(surface) = shell.surfaces.get_mut(&known) {
            if surface.represented.is_some() {
                manager.post_error(
                    wp_color_representation_manager_v1::Error::SurfaceExists,
                    "the surface has one already",
                );
            } else {
                surface.represented = Some(made);
            }
        }
    }
}

impl Dispatch<WpColorRepresentationSurfaceV1, SurfaceId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpColorRepresentationSurfaceV1,
        request: wp_color_representation_surface_v1::Request,
        id: &SurfaceId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use wp_color_representation_surface_v1::{Error, Request};

        if matches!(request, Request::Destroy) {
            return;
        }

        let Some(surface) = shell.surfaces.get_mut(id) else {
            raw.post_error(Error::Inert, "the surface is gone");
            return;
        };

        match request {
            Request::SetAlphaMode { alpha_mode } => {
                match ALPHAS
                    .into_iter()
                    .find(|(mode, _)| alpha_mode == WEnum::Value(*mode))
                {
                    Some((_, alpha)) => surface.pending.alpha = Some(alpha),

                    None => raw.post_error(Error::AlphaMode, "there is no such alpha mode"),
                }
            }

            Request::SetCoefficientsAndRange {
                coefficients,
                range,
            } => {
                let known = RANGES
                    .into_iter()
                    .find(|(ranged, _)| range == WEnum::Value(*ranged))
                    .filter(|_| coefficients == WEnum::Value(Coefficients::Identity));

                match known {
                    Some((_, range)) => surface.pending.range = Some(range),

                    None => raw.post_error(Error::Coefficients, "this was not offered"),
                }
            }

            Request::SetChromaLocation { chroma_location } => {
                if matches!(chroma_location, WEnum::Unknown(_)) {
                    raw.post_error(Error::ChromaLocation, "there is no such location");
                }
            }

            _ => {}
        }
    }

    fn destroyed(
        shell: &mut Self,
        _: ClientId,
        raw: &WpColorRepresentationSurfaceV1,
        id: &SurfaceId,
    ) {
        if let Some(surface) = shell.surfaces.get_mut(id)
            && surface.represented.take_if(|known| known == raw).is_some()
        {
            surface.pending.alpha = Some(Alpha::default());
            surface.pending.range = Some(Range::default());
        }
    }
}
