use vde_core::{Rect, Size};
use wayland_protocols::ext::background_effect::v1::server::{
    ext_background_effect_manager_v1::{self, Capability, ExtBackgroundEffectManagerV1},
    ext_background_effect_surface_v1::{self, ExtBackgroundEffectSurfaceV1},
};
use wayland_protocols_plasma::blur::server::{
    org_kde_kwin_blur::{self, OrgKdeKwinBlur},
    org_kde_kwin_blur_manager::{self, OrgKdeKwinBlurManager},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, backend::ClientId,
};

use super::{
    Shell,
    offering::Audience,
    surface::{Region, SurfaceId},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blurred {
    pub area: Rect,
    pub corner: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blurring {
    Whole,
    Within(Region),
}

impl Blurring {
    pub fn parts(&self, size: Size) -> Vec<Blurred> {
        const MOST_PARTS: usize = 8;

        let whole = Rect {
            size,
            ..Rect::default()
        };
        let region = match self {
            Self::Whole => {
                return vec![Blurred {
                    area: whole,
                    corner: 0,
                }];
            }

            Self::Within(region) => region,
        };

        let added: Vec<Rect> = region
            .steps
            .iter()
            .filter(|(is_added, _)| *is_added)
            .filter_map(|(_, area)| area.shared_with(&whole))
            .collect();
        let Some(around) = added.iter().copied().reduce(joined) else {
            return Vec::new();
        };
        let parts = region.parts();
        let covered: i64 = parts
            .iter()
            .filter_map(|part| part.shared_with(&whole))
            .map(space)
            .sum();

        let is_one_card = parts.is_empty() || covered * 20 >= space(around) * 17;

        if is_one_card || parts.len() > MOST_PARTS {
            return vec![Blurred {
                area: around,
                corner: corner_of(&added, around),
            }];
        }

        parts
            .into_iter()
            .filter_map(|part| part.shared_with(&whole))
            .map(|area| Blurred { area, corner: 0 })
            .collect()
    }
}

impl Shell {
    pub fn blurred_behind(&self, id: SurfaceId) -> Vec<Blurred> {
        self.surfaces
            .get(&id)
            .and_then(|surface| Some(surface.blurring.as_ref()?.parts(surface.size()?)))
            .unwrap_or_default()
    }

    fn blurs_behind(&mut self, id: SurfaceId, blurring: Option<Blurring>) -> bool {
        self.surfaces
            .get_mut(&id)
            .map(|surface| surface.pending.blurring = Some(blurring))
            .is_some()
    }
}

fn corner_of(added: &[Rect], around: Rect) -> i32 {
    let at_the_top = added
        .iter()
        .filter(|area| area.origin.y == around.origin.y)
        .map(|area| area.origin.x - around.origin.x)
        .min()
        .unwrap_or_default();
    let at_the_side = added
        .iter()
        .filter(|area| area.origin.x == around.origin.x)
        .map(|area| area.origin.y - around.origin.y)
        .min()
        .unwrap_or_default();
    let most = around.size.width.min(around.size.height) / 2;

    at_the_top.max(at_the_side).min(most)
}

fn joined(one: Rect, other: Rect) -> Rect {
    let left = one.origin.x.min(other.origin.x);
    let top = one.origin.y.min(other.origin.y);

    Rect::new(
        left,
        top,
        one.right().max(other.right()) - left,
        one.bottom().max(other.bottom()) - top,
    )
}

fn space(area: Rect) -> i64 {
    i64::from(area.size.width) * i64::from(area.size.height)
}

impl GlobalDispatch<ExtBackgroundEffectManagerV1, Audience> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ExtBackgroundEffectManagerV1>,
        _: &Audience,
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ()).capabilities(Capability::Blur);
    }

    fn can_view(client: Client, audience: &Audience) -> bool {
        audience.holds(&client)
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &ExtBackgroundEffectManagerV1,
        request: ext_background_effect_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let ext_background_effect_manager_v1::Request::GetBackgroundEffect { id, surface } =
            request
        else {
            return;
        };
        let Some(&known) = surface.data::<SurfaceId>() else {
            return;
        };

        let made = data.init(id, known);

        if let Some(surface) = shell.surfaces.get_mut(&known) {
            if surface.effect.is_some() {
                raw.post_error(
                    ext_background_effect_manager_v1::Error::BackgroundEffectExists,
                    "the surface has one already",
                );
            } else {
                surface.effect = Some(made);
            }
        }
    }
}

impl Dispatch<ExtBackgroundEffectSurfaceV1, SurfaceId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &ExtBackgroundEffectSurfaceV1,
        request: ext_background_effect_surface_v1::Request,
        id: &SurfaceId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let ext_background_effect_surface_v1::Request::SetBlurRegion { region } = request else {
            return;
        };
        let within = region
            .map(|region| shell.regions.get(&region).cloned().unwrap_or_default())
            .filter(|region| !region.steps.is_empty())
            .map(Blurring::Within);

        if !shell.blurs_behind(*id, within) {
            raw.post_error(
                ext_background_effect_surface_v1::Error::SurfaceDestroyed,
                "the surface is gone",
            );
        }
    }

    fn destroyed(
        shell: &mut Self,
        _: ClientId,
        raw: &ExtBackgroundEffectSurfaceV1,
        id: &SurfaceId,
    ) {
        if let Some(surface) = shell.surfaces.get_mut(id)
            && surface.effect.take_if(|known| known == raw).is_some()
        {
            surface.pending.blurring = Some(None);
        }
    }
}

impl Dispatch<OrgKdeKwinBlurManager, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &OrgKdeKwinBlurManager,
        request: org_kde_kwin_blur_manager::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            org_kde_kwin_blur_manager::Request::Create { id, surface } => {
                if let Some(&known) = surface.data::<SurfaceId>() {
                    data.init(id, known);
                    shell.blurs_behind(known, Some(Blurring::Whole));
                }
            }

            org_kde_kwin_blur_manager::Request::Unset { surface } => {
                if let Some(&known) = surface.data::<SurfaceId>() {
                    shell.blurs_behind(known, None);
                }
            }

            _ => {}
        }
    }
}

impl Dispatch<OrgKdeKwinBlur, SurfaceId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &OrgKdeKwinBlur,
        request: org_kde_kwin_blur::Request,
        id: &SurfaceId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let org_kde_kwin_blur::Request::SetRegion { region } = request {
            let within = region
                .and_then(|region| shell.regions.get(&region).cloned())
                .filter(|region| !region.steps.is_empty())
                .map_or(Blurring::Whole, Blurring::Within);

            shell.blurs_behind(*id, Some(within));
        }
    }
}

#[cfg(test)]
mod tests {
    use vde_core::{Rect, Size};

    use super::{Blurred, Blurring};
    use crate::shell::surface::Region;

    const SIZE: Size = Size {
        width: 200,
        height: 100,
    };

    fn parts(areas: &[Rect]) -> Vec<Blurred> {
        let steps = areas.iter().map(|area| (true, *area)).collect();

        Blurring::Within(Region { steps }).parts(SIZE)
    }

    #[test]
    fn a_card_told_row_by_row_is_one_card_with_its_corners() {
        const CORNER: i32 = 12;

        let mut rows = vec![Rect::new(20, 20 + CORNER, 160, 60 - 2 * CORNER)];

        for row in 0..CORNER {
            let down = f64::from(CORNER - row);
            let aside =
                CORNER - (f64::from(CORNER * CORNER) - (down - 1.0) * (down - 1.0)).sqrt() as i32;

            for y in [20 + row, 79 - row] {
                rows.push(Rect::new(20 + aside, y, 160 - 2 * aside, 1));
            }
        }

        let card = parts(&rows);

        assert_eq!(card.len(), 1);
        assert_eq!(card[0].area, Rect::new(20, 20, 160, 60));
        assert!((6..=CORNER).contains(&card[0].corner), "{card:?}");
    }

    #[test]
    fn what_lies_apart_is_blurred_apart_and_nothing_beyond_the_surface() {
        let apart = [Rect::new(0, 0, 40, 100), Rect::new(160, 0, 90, 100)];

        assert_eq!(
            parts(&apart)
                .iter()
                .map(|part| part.area)
                .collect::<Vec<_>>(),
            [Rect::new(0, 0, 40, 100), Rect::new(160, 0, 40, 100)]
        );
        assert_eq!(parts(&[Rect::new(300, 0, 10, 10)]), []);
        assert_eq!(
            Blurring::Whole.parts(SIZE)[0].area,
            Rect::new(0, 0, 200, 100)
        );
    }
}
