use std::{os::fd::AsFd, sync::Arc};

use vde_kms::Timeline;
use wayland_protocols::wp::linux_drm_syncobj::v1::server::{
    wp_linux_drm_syncobj_manager_v1::{self, WpLinuxDrmSyncobjManagerV1},
    wp_linux_drm_syncobj_surface_v1::{self, Error as Fault, WpLinuxDrmSyncobjSurfaceV1},
    wp_linux_drm_syncobj_timeline_v1::{self, WpLinuxDrmSyncobjTimelineV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, backend::ClientId,
};

use super::{
    Shell,
    buffer::Fence,
    offering::Audience,
    surface::{Change, SurfaceId},
};

#[derive(Clone, Debug)]
pub struct Point {
    timeline: Arc<Timeline>,
    at: u64,
}

impl Point {
    fn new(timeline: &WpLinuxDrmSyncobjTimelineV1, high: u32, low: u32) -> Option<Self> {
        Some(Self {
            timeline: timeline.data::<Option<Arc<Timeline>>>()?.clone()?,
            at: u64::from(high) << 32 | u64::from(low),
        })
    }

    pub fn reach(&self) {
        if let Err(error) = self.timeline.reach(self.at) {
            tracing::debug!(
                error = &error as &dyn std::error::Error,
                "a program does not hear that its picture is free"
            );
        }
    }

    pub fn fence(&self) -> Option<Fence> {
        self.timeline
            .when_reached(self.at)
            .inspect_err(|error| {
                tracing::debug!(
                    error = error as &dyn std::error::Error,
                    "a picture is not waited for"
                );
            })
            .ok()
            .map(Fence)
    }

    fn is_before(&self, other: &Self) -> bool {
        !Arc::ptr_eq(&self.timeline, &other.timeline) || self.at < other.at
    }
}

pub fn agreed(raw: &WpLinuxDrmSyncobjSurfaceV1, change: &mut Change) -> Option<Fence> {
    let (acquire, release) = (change.acquire.take(), change.release.take());
    let attached = change.attached.as_mut().and_then(Option::as_mut);
    let Some(attached) = attached else {
        if acquire.is_some() || release.is_some() {
            raw.post_error(Fault::NoBuffer, "a point belongs to a picture");
        }

        return None;
    };

    if attached.drawn().is_none() {
        raw.post_error(
            Fault::UnsupportedBuffer,
            "the picture was not drawn by a GPU",
        );
        return None;
    }

    match (acquire, release) {
        (None, _) => {
            raw.post_error(Fault::NoAcquirePoint, "when is the picture drawn?");
            None
        }

        (_, None) => {
            raw.post_error(Fault::NoReleasePoint, "when is the picture free?");
            None
        }

        (Some(acquire), Some(release)) if !acquire.is_before(&release) => {
            raw.post_error(
                Fault::ConflictingPoints,
                "a picture is free only after it was drawn",
            );
            None
        }

        (Some(acquire), Some(release)) => {
            attached.release = Some(release);
            acquire.fence()
        }
    }
}

impl GlobalDispatch<WpLinuxDrmSyncobjManagerV1, Audience> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WpLinuxDrmSyncobjManagerV1>,
        _: &Audience,
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }

    fn can_view(client: Client, audience: &Audience) -> bool {
        audience.holds(&client)
    }
}

impl Dispatch<WpLinuxDrmSyncobjManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpLinuxDrmSyncobjManagerV1,
        request: wp_linux_drm_syncobj_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            wp_linux_drm_syncobj_manager_v1::Request::GetSurface { id, surface } => {
                let Some(&known) = surface.data::<SurfaceId>() else {
                    return;
                };
                let made = data.init(id, known);

                if let Some(surface) = shell.surfaces.get_mut(&known) {
                    if surface.timed.is_some() {
                        raw.post_error(
                            wp_linux_drm_syncobj_manager_v1::Error::SurfaceExists,
                            "the surface has its points already",
                        );
                    } else {
                        surface.timed = Some(made);
                    }
                }
            }

            wp_linux_drm_syncobj_manager_v1::Request::ImportTimeline { id, fd } => {
                let timeline = shell
                    .timelines
                    .as_ref()
                    .and_then(|timelines| timelines.given(fd.as_fd()).ok())
                    .map(Arc::new);

                if timeline.is_none() {
                    raw.post_error(
                        wp_linux_drm_syncobj_manager_v1::Error::InvalidTimeline,
                        "this is no timeline",
                    );
                }

                data.init(id, timeline);
            }

            _ => {}
        }
    }
}

impl Dispatch<WpLinuxDrmSyncobjTimelineV1, Option<Arc<Timeline>>> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WpLinuxDrmSyncobjTimelineV1,
        _: wp_linux_drm_syncobj_timeline_v1::Request,
        _: &Option<Arc<Timeline>>,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WpLinuxDrmSyncobjSurfaceV1, SurfaceId> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &WpLinuxDrmSyncobjSurfaceV1,
        request: wp_linux_drm_syncobj_surface_v1::Request,
        id: &SurfaceId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let surface = shell.surfaces.get_mut(id);

        match request {
            wp_linux_drm_syncobj_surface_v1::Request::Destroy => {}

            wp_linux_drm_syncobj_surface_v1::Request::SetAcquirePoint {
                timeline,
                point_hi,
                point_lo,
            } if let Some(surface) = surface => {
                surface.pending.acquire = Point::new(&timeline, point_hi, point_lo);
            }

            wp_linux_drm_syncobj_surface_v1::Request::SetReleasePoint {
                timeline,
                point_hi,
                point_lo,
            } if let Some(surface) = surface => {
                surface.pending.release = Point::new(&timeline, point_hi, point_lo);
            }

            _ => raw.post_error(Fault::NoSurface, "the surface is gone"),
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &WpLinuxDrmSyncobjSurfaceV1, id: &SurfaceId) {
        if let Some(surface) = shell.surfaces.get_mut(id)
            && surface.timed.as_ref() == Some(raw)
        {
            surface.timed = None;
            surface.pending.acquire = None;
            surface.pending.release = None;
        }
    }
}
