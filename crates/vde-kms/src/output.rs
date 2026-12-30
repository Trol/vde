use std::{
    io,
    os::fd::{AsRawFd, BorrowedFd},
    rc::Rc,
};

use drm::control::{
    AtomicCommitFlags, Device as ControlDevice, atomic::AtomicModeReq, connector, crtc, plane,
};
use vde_core::{DmaBuf, Size};

use crate::{
    card::Connector,
    error::Result,
    node::{NOTHING, Node, Properties},
    picture::Picture,
};

const LIT: u64 = 1;
const UPRIGHT: u64 = 1;
const WHOLLY_OPAQUE: u64 = 0xffff;
const FRACTION_BITS: u32 = 16;

pub(crate) struct Route {
    pub connector: connector::Handle,
    pub crtc: crtc::Handle,
    pub plane: plane::Handle,
}

pub struct Output {
    pub connector: Connector,
    pub modifiers: Vec<u64>,
    pub(crate) route: Route,
    of_connector: Properties,
    of_crtc: Properties,
    of_plane: Properties,
    size: (u16, u16),
    mode: u64,
    takes_modifiers: bool,
    is_lit: bool,
    node: Rc<Node>,
}

impl Output {
    pub(crate) fn on(
        node: &Rc<Node>,
        route: Route,
        connector: Connector,
        mode: &drm::control::Mode,
        layouts: Option<Vec<u64>>,
    ) -> io::Result<Self> {
        Ok(Self {
            connector,
            modifiers: layouts.clone().unwrap_or_else(|| vec![DmaBuf::LINEAR]),
            of_connector: Properties::of(node, route.connector)?,
            of_crtc: Properties::of(node, route.crtc)?,
            of_plane: Properties::of(node, route.plane)?,
            size: mode.size(),
            mode: node.create_property_blob(mode)?.into(),
            takes_modifiers: layouts.is_some(),
            is_lit: false,
            route,
            node: Rc::clone(node),
        })
    }

    pub const fn crtc(&self) -> crtc::Handle {
        self.route.crtc
    }

    pub fn size(&self) -> Size {
        Size {
            width: self.size.0.into(),
            height: self.size.1.into(),
        }
    }

    pub fn picture(&self, buffer: &DmaBuf) -> Result<Picture> {
        Picture::of(&self.node, buffer, self.takes_modifiers)
    }

    pub const fn was_taken_away(&mut self) {
        self.is_lit = false;
    }

    pub fn show(&mut self, picture: &Picture, ready: Option<BorrowedFd<'_>>) -> Result<()> {
        let mut request = AtomicModeReq::new();
        let crtc = u64::from(u32::from(self.route.crtc));
        let [width, height] = [self.size.0, self.size.1].map(u64::from);

        self.of_plane.set(
            &mut request,
            &[
                ("FB_ID", u32::from(picture.handle).into()),
                ("CRTC_ID", crtc),
                ("SRC_X", 0),
                ("SRC_Y", 0),
                ("SRC_W", width << FRACTION_BITS),
                ("SRC_H", height << FRACTION_BITS),
                ("CRTC_X", 0),
                ("CRTC_Y", 0),
                ("CRTC_W", width),
                ("CRTC_H", height),
            ],
        )?;

        if let Some(ready) = ready {
            let fence = i64::from(ready.as_raw_fd()).cast_unsigned();

            self.of_plane.set(&mut request, &[("IN_FENCE_FD", fence)])?;
        }

        let how = if self.is_lit {
            AtomicCommitFlags::NONBLOCK
        } else {
            self.light(&mut request, crtc)?;
            AtomicCommitFlags::ALLOW_MODESET
        };

        self.node
            .commit(how | AtomicCommitFlags::PAGE_FLIP_EVENT, request)?;
        self.is_lit = true;

        Ok(())
    }

    fn light(&self, request: &mut AtomicModeReq, crtc: u64) -> Result<()> {
        self.of_connector.set(request, &[("CRTC_ID", crtc)])?;
        self.of_connector.set_if_known(
            request,
            &[("HDR_OUTPUT_METADATA", NOTHING), ("Colorspace", NOTHING)],
        );

        self.of_crtc
            .set(request, &[("MODE_ID", self.mode), ("ACTIVE", LIT)])?;
        self.of_crtc.set_if_known(
            request,
            &[
                ("CTM", NOTHING),
                ("DEGAMMA_LUT", NOTHING),
                ("GAMMA_LUT", NOTHING),
                ("VRR_ENABLED", NOTHING),
            ],
        );

        self.of_plane
            .set_if_known(request, &[("alpha", WHOLLY_OPAQUE), ("rotation", UPRIGHT)]);
        Ok(())
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.node.destroy_property_blob(self.mode);
    }
}

pub(crate) fn clear_for(node: &Node, outputs: &[&Output]) -> Result<()> {
    let mut request = AtomicModeReq::new();
    let mut kept = Vec::new();
    let mut is_empty = true;
    let failed = node.connectors_failed();
    let handles = node.resource_handles().map_err(&failed)?;

    for connector in handles.connectors() {
        let told = Properties::of(node, *connector).map_err(&failed)?;
        let lights = told.value("CRTC_ID");

        if lights == NOTHING {
            continue;
        }

        let stays = outputs.iter().find(|output| {
            output.route.connector == *connector
                && u64::from(u32::from(output.route.crtc)) == lights
        });

        if let Some(output) = stays {
            kept.push((output.route.crtc, output.route.plane));
        } else {
            told.set(&mut request, &[("CRTC_ID", NOTHING)])?;
            is_empty = false;
        }
    }

    for crtc in handles.crtcs() {
        let told = Properties::of(node, *crtc).map_err(&failed)?;
        let is_used = told.value("ACTIVE") != NOTHING || told.value("MODE_ID") != NOTHING;

        if is_used && !kept.iter().any(|(stays, _)| stays == crtc) {
            told.set(&mut request, &[("ACTIVE", NOTHING), ("MODE_ID", NOTHING)])?;
            is_empty = false;
        }
    }

    for plane in node.plane_handles().map_err(&failed)? {
        let told = Properties::of(node, plane).map_err(&failed)?;
        let lies_on = told.value("CRTC_ID");
        let stays = kept
            .iter()
            .any(|(crtc, kept)| *kept == plane && u64::from(u32::from(*crtc)) == lies_on);

        if told.value("FB_ID") != NOTHING && !stays {
            told.set(&mut request, &[("FB_ID", NOTHING), ("CRTC_ID", NOTHING)])?;
            is_empty = false;
        }
    }

    if is_empty {
        return Ok(());
    }

    node.commit(AtomicCommitFlags::ALLOW_MODESET, request)
}
