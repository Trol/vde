use vde_color::{Alpha, Chroma, Coefficients as Known, Range};
use wayland_protocols::wp::color_representation::v1::server::{
    wp_color_representation_manager_v1::{self, WpColorRepresentationManagerV1},
    wp_color_representation_surface_v1::{
        self, AlphaMode, ChromaLocation, Coefficients, Range as Ranged,
        WpColorRepresentationSurfaceV1,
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

const COEFFICIENTS: [(Coefficients, Option<Known>); 4] = [
    (Coefficients::Identity, None),
    (Coefficients::Bt601, Some(Known::Bt601)),
    (Coefficients::Bt709, Some(Known::Bt709)),
    (Coefficients::Bt2020, Some(Known::Bt2020)),
];
const CHROMAS: [(ChromaLocation, Chroma); 6] = [
    (ChromaLocation::Type0, Chroma::Left),
    (ChromaLocation::Type1, Chroma::Middle),
    (ChromaLocation::Type2, Chroma::TopLeft),
    (ChromaLocation::Type3, Chroma::Top),
    (ChromaLocation::Type4, Chroma::BottomLeft),
    (ChromaLocation::Type5, Chroma::Bottom),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coded {
    InRgb(Range),
    InYuv(Known, Range),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub alpha: Alpha,
    pub coded: Option<Coded>,
    pub chroma: Option<Chroma>,
}

fn offered() -> impl Iterator<Item = (Coefficients, Ranged, Coded)> {
    COEFFICIENTS.into_iter().flat_map(|(coefficients, known)| {
        RANGES.map(|(ranged, range)| {
            let coded = known.map_or(Coded::InRgb(range), |known| Coded::InYuv(known, range));

            (coefficients, ranged, coded)
        })
    })
}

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

        for (coefficients, range, _) in offered() {
            raw.supported_coefficients_and_ranges(coefficients, range);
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
                let known = offered().find(|(known, ranged, _)| {
                    coefficients == WEnum::Value(*known) && range == WEnum::Value(*ranged)
                });

                match known {
                    Some((_, _, coded)) => surface.pending.coded = Some(Some(coded)),

                    None => raw.post_error(Error::Coefficients, "this was not offered"),
                }
            }

            Request::SetChromaLocation { chroma_location } => {
                match CHROMAS
                    .into_iter()
                    .find(|(known, _)| chroma_location == WEnum::Value(*known))
                {
                    Some((_, chroma)) => surface.pending.chroma = Some(Some(chroma)),
                    None => raw.post_error(Error::ChromaLocation, "there is no such location"),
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
            surface.pending.coded = Some(None);
            surface.pending.chroma = Some(None);
        }
    }
}
