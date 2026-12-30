use std::{
    collections::HashMap,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
};

use vde_protocol::server::vde_copies_v1::{self, VdeCopiesV1};
use wayland_protocols::{
    ext::data_control::v1::server::{
        ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
        ext_data_control_manager_v1::{self, ExtDataControlManagerV1},
        ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
        ext_data_control_source_v1::{self, ExtDataControlSourceV1},
    },
    wp::primary_selection::zv1::server::{
        zwp_primary_selection_device_manager_v1::{self, ZwpPrimarySelectionDeviceManagerV1},
        zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1},
        zwp_primary_selection_offer_v1::{self, ZwpPrimarySelectionOfferV1},
        zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1},
    },
};
use wayland_protocols_wlr::data_control::v1::server::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::{self, ZwlrDataControlManagerV1},
    zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
    zwlr_data_control_source_v1::{self, ZwlrDataControlSourceV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, Resource,
    backend::ClientId,
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{self, DndAction, WlDataDeviceManager},
        wl_data_offer::WlDataOffer,
        wl_data_source::{self, WlDataSource},
    },
};

use super::{Shell, dragging::Offered, surface::SurfaceId};

const PRIMARY_SINCE: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Copied,
    Selected,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Source {
    Data(WlDataSource),
    Primary(ZwpPrimarySelectionSourceV1),
    Control(ExtDataControlSourceV1),
    OlderControl(ZwlrDataControlSourceV1),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Device {
    Data(WlDataDevice),
    Primary(ZwpPrimarySelectionDeviceV1),
    Control(ExtDataControlDeviceV1),
    OlderControl(ZwlrDataControlDeviceV1),
}

#[derive(Debug)]
pub struct Given {
    pub kinds: Vec<String>,
    pub actions: DndAction,
    is_used: bool,
}

#[derive(Default)]
pub struct Clipboard {
    devices: Vec<Device>,
    heard_where_from: Vec<VdeCopiesV1>,
    given: HashMap<Source, Given>,
    copied: Option<Source>,
    selected: Option<Source>,
}

impl Default for Given {
    fn default() -> Self {
        Self {
            kinds: Vec::new(),
            actions: DndAction::None,
            is_used: false,
        }
    }
}

impl Source {
    pub fn send(&self, kind: String, to: BorrowedFd<'_>) {
        match self {
            Self::Data(source) => source.send(kind, to),
            Self::Primary(source) => source.send(kind, to),
            Self::Control(source) => source.send(kind, to),
            Self::OlderControl(source) => source.send(kind, to),
        }
    }

    pub fn is_there(&self) -> bool {
        match self {
            Self::Data(source) => source.is_alive(),
            Self::Primary(source) => source.is_alive(),
            Self::Control(source) => source.is_alive(),
            Self::OlderControl(source) => source.is_alive(),
        }
    }

    fn cancelled(&self) {
        match self {
            Self::Data(source) => source.cancelled(),
            Self::Primary(source) => source.cancelled(),
            Self::Control(source) => source.cancelled(),
            Self::OlderControl(source) => source.cancelled(),
        }
    }
}

impl Device {
    fn is_of(&self, other: &impl Resource) -> bool {
        match self {
            Self::Data(device) => device.id().same_client_as(&other.id()),
            Self::Primary(device) => device.id().same_client_as(&other.id()),
            Self::Control(device) => device.id().same_client_as(&other.id()),
            Self::OlderControl(device) => device.id().same_client_as(&other.id()),
        }
    }

    const fn is_told_always(&self) -> bool {
        matches!(self, Self::Control(_) | Self::OlderControl(_))
    }

    fn shows_nothing(&self) {
        match self {
            Self::Data(device) => device.selection(None),
            Self::Primary(device) => device.selection(None),

            Self::Control(device) => {
                device.selection(None);
                device.primary_selection(None);
            }

            Self::OlderControl(device) => {
                device.selection(None);

                if device.version() >= PRIMARY_SINCE {
                    device.primary_selection(None);
                }
            }
        }
    }
}

impl Clipboard {
    const fn on(&mut self, shelf: Shelf) -> &mut Option<Source> {
        match shelf {
            Shelf::Copied => &mut self.copied,
            Shelf::Selected => &mut self.selected,
        }
    }

    pub(super) fn hears_where_from(&mut self, listener: VdeCopiesV1) {
        self.heard_where_from.push(listener);
    }

    pub fn given(&self, source: &Source) -> Option<&Given> {
        self.given.get(source)
    }

    pub fn devices_of<'a>(
        &'a self,
        of: &'a impl Resource,
    ) -> impl Iterator<Item = &'a WlDataDevice> {
        self.devices.iter().filter_map(|device| match device {
            Device::Data(raw) if device.is_of(of) => Some(raw),
            _ => None,
        })
    }

    fn may_give(&mut self, source: &Source, kind: String) {
        const MOST_KINDS: usize = 1024;

        if let Some(given) = self.given.get_mut(source)
            && given.kinds.len() < MOST_KINDS
        {
            given.kinds.push(kind);
        }
    }
}

impl Shell {
    pub(super) fn take_back_the_clipboard(&mut self) {
        let devices = std::mem::take(&mut self.clipboard.devices);
        let (kept, refused): (Vec<Device>, Vec<Device>) =
            devices.into_iter().partition(|device| match device {
                Device::Control(raw) => self.still_lets::<ExtDataControlManagerV1>(raw),
                Device::OlderControl(raw) => self.still_lets::<ZwlrDataControlManagerV1>(raw),
                Device::Data(_) | Device::Primary(_) => true,
            });

        self.clipboard.devices = kept;

        for device in refused {
            match device {
                Device::Control(raw) => raw.finished(),
                Device::OlderControl(raw) => raw.finished(),
                Device::Data(_) | Device::Primary(_) => {}
            }
        }
    }

    pub(super) fn offer_what_was_copied(&self) {
        let Some(focused) = self.seat.typed_into.and_then(|id| self.surfaces.get(&id)) else {
            return;
        };

        for device in &self.clipboard.devices {
            if device.is_of(&focused.raw) && !device.is_told_always() {
                self.offer_to(device, Shelf::Copied);
                self.offer_to(device, Shelf::Selected);
            }
        }
    }

    fn offer_to(&self, device: &Device, shelf: Shelf) {
        let source = match shelf {
            Shelf::Copied => &self.clipboard.copied,
            Shelf::Selected => &self.clipboard.selected,
        };

        match (device, shelf) {
            (Device::Data(device), Shelf::Copied) => {
                let offered = source
                    .as_ref()
                    .map(|source| Offered::copied(source.clone()));
                let offer = offered.and_then(|offered| self.data_offer(device, offered));

                device.selection(offer.as_ref());
            }

            (Device::Primary(device), Shelf::Selected) => {
                let offer = self.made(
                    device,
                    source,
                    |offer: &ZwpPrimarySelectionOfferV1, kinds| {
                        device.data_offer(offer);
                        kinds.iter().for_each(|kind| offer.offer(kind.clone()));
                    },
                );

                device.selection(offer.as_ref());
            }

            (Device::Control(device), shelf) if !self.is_locked() => {
                let offer = self.made(device, source, |offer: &ExtDataControlOfferV1, kinds| {
                    device.data_offer(offer);
                    kinds.iter().for_each(|kind| offer.offer(kind.clone()));
                });

                match shelf {
                    Shelf::Copied => device.selection(offer.as_ref()),
                    Shelf::Selected => device.primary_selection(offer.as_ref()),
                }
            }

            (Device::OlderControl(device), Shelf::Selected) if device.version() < PRIMARY_SINCE => {
            }

            (Device::OlderControl(device), shelf) if !self.is_locked() => {
                let offer = self.made(device, source, |offer: &ZwlrDataControlOfferV1, kinds| {
                    device.data_offer(offer);
                    kinds.iter().for_each(|kind| offer.offer(kind.clone()));
                });

                match shelf {
                    Shelf::Copied => device.selection(offer.as_ref()),
                    Shelf::Selected => device.primary_selection(offer.as_ref()),
                }
            }

            _ => {}
        }
    }

    pub(super) fn data_offer(
        &self,
        device: &WlDataDevice,
        offered: Offered,
    ) -> Option<WlDataOffer> {
        let given = self.clipboard.given(&offered.source)?;
        let offer = device
            .client()?
            .create_resource::<WlDataOffer, _, Self>(&self.handle, device.version(), offered)
            .ok()?;

        device.data_offer(&offer);

        for kind in &given.kinds {
            offer.offer(kind.clone());
        }

        Some(offer)
    }

    fn made<O>(
        &self,
        device: &impl Resource,
        source: &Option<Source>,
        announced: impl FnOnce(&O, &[String]),
    ) -> Option<O>
    where
        O: Resource + 'static,
        Self: Dispatch<O, Source>,
    {
        let source = source.as_ref()?;
        let given = self.clipboard.given(source)?;
        let offer = device
            .client()?
            .create_resource::<O, _, Self>(
                &self.handle,
                device.version().min(O::interface().version),
                source.clone(),
            )
            .ok()?;

        announced(&offer, &given.kinds);
        Some(offer)
    }

    pub(super) fn tell_the_controllers(&self) {
        for device in &self.clipboard.devices {
            if device.is_told_always() {
                self.offer_to(device, Shelf::Copied);
                self.offer_to(device, Shelf::Selected);
            }
        }
    }

    fn put_on(&mut self, shelf: Shelf, source: Option<Source>) {
        if let Some(given) = source
            .as_ref()
            .and_then(|source| self.clipboard.given.get_mut(source))
        {
            given.is_used = true;
        }

        let known = self.clipboard.on(shelf);
        let is_the_same = *known == source;
        let before = std::mem::replace(known, source);

        if let Some(before) = before.filter(|_| !is_the_same) {
            before.cancelled();
        }

        if shelf == Shelf::Copied && self.clipboard.on(shelf).is_some() {
            self.tell_where_it_was_copied();
        }

        self.tell_of(shelf);
    }

    fn tell_where_it_was_copied(&self) {
        let Some(app_id) = self
            .program_typed_into()
            .filter(|app_id| !app_id.is_empty())
        else {
            return;
        };

        for listener in &self.clipboard.heard_where_from {
            listener.made_in(app_id.to_owned());
        }
    }

    fn program_typed_into(&self) -> Option<&str> {
        let typed_into = self.seat.typed_into?;
        let window = self.window_typed_within(typed_into)?;

        self.toplevels
            .get(&window)
            .map(|toplevel| toplevel.app_id.as_str())
    }

    fn tell_of(&self, shelf: Shelf) {
        let focused = self.seat.typed_into.and_then(|id| self.surfaces.get(&id));

        for device in &self.clipboard.devices {
            let is_told = device.is_told_always()
                || focused.is_some_and(|focused| device.is_of(&focused.raw));

            if is_told {
                self.offer_to(device, shelf);
            }
        }
    }

    fn is_known_now(&mut self, device: Device) {
        let is_told = device.is_told_always()
            || self
                .seat
                .typed_into
                .and_then(|id| self.surfaces.get(&id))
                .is_some_and(|surface| device.is_of(&surface.raw));

        if is_told {
            self.offer_to(&device, Shelf::Copied);
            self.offer_to(&device, Shelf::Selected);
        }

        self.clipboard.devices.push(device);
    }

    fn put_if_typed_into(&mut self, device: &impl Resource, shelf: Shelf, source: Option<Source>) {
        let is_typed_into = self
            .seat
            .typed_into
            .and_then(|id| self.surfaces.get(&id))
            .is_some_and(|surface| surface.raw.id().same_client_as(&device.id()));

        if is_typed_into {
            self.put_on(shelf, source);
        } else if let Some(source) = source {
            source.cancelled();
        }
    }

    fn is_given(&mut self, source: Source) {
        self.clipboard.given.insert(source, Given::default());
    }

    fn is_given_no_more(&mut self, source: &Source) {
        self.clipboard.given.remove(source);

        for shelf in [Shelf::Copied, Shelf::Selected] {
            if self.clipboard.on(shelf).as_ref() == Some(source) {
                *self.clipboard.on(shelf) = None;
                self.tell_of(shelf);
            }
        }
    }

    fn is_put_already(&self, source: &Source) -> bool {
        self.clipboard
            .given
            .get(source)
            .is_some_and(|given| given.is_used)
    }

    fn offer_from_control(&mut self, source: Source, mime_type: String) -> bool {
        if self.is_put_already(&source) {
            return false;
        }

        self.clipboard.may_give(&source, mime_type);
        true
    }

    fn set_from_control(&mut self, shelf: Shelf, source: Option<Source>) -> bool {
        if self.is_locked() {
            return true;
        }

        if source
            .as_ref()
            .is_some_and(|source| self.is_put_already(source))
        {
            return false;
        }

        self.put_on(shelf, source);
        true
    }

    fn receive_from_control(&self, source: &Source, mime_type: String, fd: OwnedFd) {
        if !self.is_locked() {
            source.send(mime_type, fd.as_fd());
        }
    }
}

impl Dispatch<VdeCopiesV1, ()> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &VdeCopiesV1,
        _: vde_copies_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(shell: &mut Self, _: ClientId, listener: &VdeCopiesV1, (): &()) {
        shell
            .clipboard
            .heard_where_from
            .retain(|known| known != listener);
    }
}

impl Dispatch<WlDataDeviceManager, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &WlDataDeviceManager,
        request: wl_data_device_manager::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_data_device_manager::Request::CreateDataSource { id } => {
                shell.is_given(Source::Data(data.init(id, ())));
            }

            wl_data_device_manager::Request::GetDataDevice { id, .. } => {
                shell.is_known_now(Device::Data(data.init(id, ())));
            }

            _ => {}
        }
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        _: &ZwpPrimarySelectionDeviceManagerV1,
        request: zwp_primary_selection_device_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwp_primary_selection_device_manager_v1::Request::CreateSource { id } => {
                shell.is_given(Source::Primary(data.init(id, ())));
            }

            zwp_primary_selection_device_manager_v1::Request::GetDevice { id, .. } => {
                shell.is_known_now(Device::Primary(data.init(id, ())));
            }

            _ => {}
        }
    }
}

impl Dispatch<ExtDataControlManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        client: &Client,
        _: &ExtDataControlManagerV1,
        request: ext_data_control_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            ext_data_control_manager_v1::Request::CreateDataSource { id } => {
                shell.is_given(Source::Control(data.init(id, ())));
            }

            ext_data_control_manager_v1::Request::GetDataDevice { id, .. } => {
                let device = Device::Control(data.init(id, ()));

                if shell.gives::<ExtDataControlManagerV1>(client) {
                    shell.is_known_now(device);
                } else {
                    device.shows_nothing();
                }
            }

            _ => {}
        }
    }
}

impl Dispatch<ZwlrDataControlManagerV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        client: &Client,
        _: &ZwlrDataControlManagerV1,
        request: zwlr_data_control_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_data_control_manager_v1::Request::CreateDataSource { id } => {
                shell.is_given(Source::OlderControl(data.init(id, ())));
            }

            zwlr_data_control_manager_v1::Request::GetDataDevice { id, .. } => {
                let device = Device::OlderControl(data.init(id, ()));

                if shell.gives::<ZwlrDataControlManagerV1>(client) {
                    shell.is_known_now(device);
                } else {
                    device.shows_nothing();
                }
            }

            _ => {}
        }
    }
}

impl Dispatch<WlDataSource, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        source: &WlDataSource,
        request: wl_data_source::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let given = Source::Data(source.clone());

        match request {
            wl_data_source::Request::Offer { mime_type } => {
                shell.clipboard.may_give(&given, mime_type);
            }

            wl_data_source::Request::SetActions { dnd_actions } => {
                if let (Some(given), Ok(actions)) = (
                    shell.clipboard.given.get_mut(&given),
                    dnd_actions.into_result(),
                ) {
                    given.actions = actions;
                }
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, source: &WlDataSource, (): &()) {
        let source = Source::Data(source.clone());

        shell.is_dragged_no_more(&source);
        shell.is_given_no_more(&source);
    }
}

impl Dispatch<ZwpPrimarySelectionSourceV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        source: &ZwpPrimarySelectionSourceV1,
        request: zwp_primary_selection_source_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwp_primary_selection_source_v1::Request::Offer { mime_type } = request {
            shell
                .clipboard
                .may_give(&Source::Primary(source.clone()), mime_type);
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, source: &ZwpPrimarySelectionSourceV1, (): &()) {
        shell.is_given_no_more(&Source::Primary(source.clone()));
    }
}

impl Dispatch<ExtDataControlSourceV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        source: &ExtDataControlSourceV1,
        request: ext_data_control_source_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let ext_data_control_source_v1::Request::Offer { mime_type } = request
            && !shell.offer_from_control(Source::Control(source.clone()), mime_type)
        {
            source.post_error(
                ext_data_control_source_v1::Error::InvalidOffer,
                "the source is in use already",
            );
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, source: &ExtDataControlSourceV1, (): &()) {
        shell.is_given_no_more(&Source::Control(source.clone()));
    }
}

impl Dispatch<ZwlrDataControlSourceV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        source: &ZwlrDataControlSourceV1,
        request: zwlr_data_control_source_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_data_control_source_v1::Request::Offer { mime_type } = request
            && !shell.offer_from_control(Source::OlderControl(source.clone()), mime_type)
        {
            source.post_error(
                zwlr_data_control_source_v1::Error::InvalidOffer,
                "the source is in use already",
            );
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, source: &ZwlrDataControlSourceV1, (): &()) {
        shell.is_given_no_more(&Source::OlderControl(source.clone()));
    }
}

impl Dispatch<WlDataDevice, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        device: &WlDataDevice,
        request: wl_data_device::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_data_device::Request::SetSelection { source, .. } => {
                shell.put_if_typed_into(device, Shelf::Copied, source.map(Source::Data));
            }

            wl_data_device::Request::StartDrag {
                source,
                origin,
                icon,
                ..
            } => {
                let known = |surface: &wayland_server::protocol::wl_surface::WlSurface| {
                    surface.data::<SurfaceId>().copied()
                };
                let icon = icon.as_ref().and_then(known);

                if icon.is_some_and(|icon| !shell.is_a_dragged_picture(icon)) {
                    device.post_error(
                        wl_data_device::Error::Role,
                        "the surface is something else already",
                    );
                } else if let Some(origin) = known(&origin) {
                    shell.begin_to_drag(source, origin, icon);
                }
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, device: &WlDataDevice, (): &()) {
        let device = Device::Data(device.clone());

        shell.clipboard.devices.retain(|known| *known != device);
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        device: &ZwpPrimarySelectionDeviceV1,
        request: zwp_primary_selection_device_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwp_primary_selection_device_v1::Request::SetSelection { source, .. } = request {
            shell.put_if_typed_into(device, Shelf::Selected, source.map(Source::Primary));
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, device: &ZwpPrimarySelectionDeviceV1, (): &()) {
        let device = Device::Primary(device.clone());

        shell.clipboard.devices.retain(|known| *known != device);
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        client: &Client,
        device: &ExtDataControlDeviceV1,
        request: ext_data_control_device_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let (shelf, source) = match request {
            ext_data_control_device_v1::Request::SetSelection { source } => {
                (Shelf::Copied, source.map(Source::Control))
            }

            ext_data_control_device_v1::Request::SetPrimarySelection { source } => {
                (Shelf::Selected, source.map(Source::Control))
            }

            _ => return,
        };

        if !shell.lets::<ExtDataControlManagerV1>(client) {
            if let Some(source) = source {
                source.cancelled();
            }
        } else if !shell.set_from_control(shelf, source) {
            device.post_error(
                ext_data_control_device_v1::Error::UsedSource,
                "the source is in use already",
            );
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, device: &ExtDataControlDeviceV1, (): &()) {
        let device = Device::Control(device.clone());

        shell.clipboard.devices.retain(|known| *known != device);
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        client: &Client,
        device: &ZwlrDataControlDeviceV1,
        request: zwlr_data_control_device_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let (shelf, source) = match request {
            zwlr_data_control_device_v1::Request::SetSelection { source } => {
                (Shelf::Copied, source.map(Source::OlderControl))
            }

            zwlr_data_control_device_v1::Request::SetPrimarySelection { source } => {
                (Shelf::Selected, source.map(Source::OlderControl))
            }

            _ => return,
        };

        if !shell.lets::<ZwlrDataControlManagerV1>(client) {
            if let Some(source) = source {
                source.cancelled();
            }
        } else if !shell.set_from_control(shelf, source) {
            device.post_error(
                zwlr_data_control_device_v1::Error::UsedSource,
                "the source is in use already",
            );
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, device: &ZwlrDataControlDeviceV1, (): &()) {
        let device = Device::OlderControl(device.clone());

        shell.clipboard.devices.retain(|known| *known != device);
    }
}

impl Dispatch<ZwpPrimarySelectionOfferV1, Source> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwpPrimarySelectionOfferV1,
        request: zwp_primary_selection_offer_v1::Request,
        source: &Source,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwp_primary_selection_offer_v1::Request::Receive { mime_type, fd } = request {
            source.send(mime_type, fd.as_fd());
        }
    }
}

impl Dispatch<ExtDataControlOfferV1, Source> for Shell {
    fn request(
        shell: &mut Self,
        client: &Client,
        _: &ExtDataControlOfferV1,
        request: ext_data_control_offer_v1::Request,
        source: &Source,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let ext_data_control_offer_v1::Request::Receive { mime_type, fd } = request
            && shell.lets::<ExtDataControlManagerV1>(client)
        {
            shell.receive_from_control(source, mime_type, fd);
        }
    }
}

impl Dispatch<ZwlrDataControlOfferV1, Source> for Shell {
    fn request(
        shell: &mut Self,
        client: &Client,
        _: &ZwlrDataControlOfferV1,
        request: zwlr_data_control_offer_v1::Request,
        source: &Source,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_data_control_offer_v1::Request::Receive { mime_type, fd } = request
            && shell.lets::<ZwlrDataControlManagerV1>(client)
        {
            shell.receive_from_control(source, mime_type, fd);
        }
    }
}
