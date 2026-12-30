use std::{
    collections::HashMap,
    os::fd::{AsFd, BorrowedFd},
};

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
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    backend::ClientId,
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{self, DndAction, WlDataDeviceManager},
        wl_data_offer::WlDataOffer,
        wl_data_source::{self, WlDataSource},
    },
};

use super::{Shell, dragging::Offered, surface::SurfaceId};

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Device {
    Data(WlDataDevice),
    Primary(ZwpPrimarySelectionDeviceV1),
    Control(ExtDataControlDeviceV1),
}

#[derive(Debug)]
pub struct Given {
    pub kinds: Vec<String>,
    pub actions: DndAction,
}

#[derive(Default)]
pub struct Clipboard {
    devices: Vec<Device>,
    given: HashMap<Source, Given>,
    copied: Option<Source>,
    selected: Option<Source>,
}

impl Default for Given {
    fn default() -> Self {
        Self {
            kinds: Vec::new(),
            actions: DndAction::None,
        }
    }
}

impl Source {
    pub fn send(&self, kind: String, to: BorrowedFd<'_>) {
        match self {
            Self::Data(source) => source.send(kind, to),
            Self::Primary(source) => source.send(kind, to),
            Self::Control(source) => source.send(kind, to),
        }
    }

    fn cancelled(&self) {
        match self {
            Self::Data(source) => source.cancelled(),
            Self::Primary(source) => source.cancelled(),
            Self::Control(source) => source.cancelled(),
        }
    }
}

impl Device {
    fn is_of(&self, other: &impl Resource) -> bool {
        match self {
            Self::Data(device) => device.id().same_client_as(&other.id()),
            Self::Primary(device) => device.id().same_client_as(&other.id()),
            Self::Control(device) => device.id().same_client_as(&other.id()),
        }
    }

    const fn is_told_always(&self) -> bool {
        matches!(self, Self::Control(_))
    }
}

impl Clipboard {
    const fn on(&mut self, shelf: Shelf) -> &mut Option<Source> {
        match shelf {
            Shelf::Copied => &mut self.copied,
            Shelf::Selected => &mut self.selected,
        }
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
        if let Some(given) = self.given.get_mut(source) {
            given.kinds.push(kind);
        }
    }
}

impl Shell {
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

            (Device::Control(device), shelf) => {
                let offer = self.made(device, source, |offer: &ExtDataControlOfferV1, kinds| {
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
            .create_resource::<O, _, Self>(&self.handle, device.version(), source.clone())
            .ok()?;

        announced(&offer, &given.kinds);
        Some(offer)
    }

    fn put_on(&mut self, shelf: Shelf, source: Option<Source>) {
        let known = self.clipboard.on(shelf);
        let is_the_same = *known == source;
        let before = std::mem::replace(known, source);

        if let Some(before) = before.filter(|_| !is_the_same) {
            before.cancelled();
        }

        self.tell_of(shelf);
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
        [&self.clipboard.copied, &self.clipboard.selected].contains(&&Some(source.clone()))
    }
}

impl GlobalDispatch<WlDataDeviceManager, ()> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlDataDeviceManager>,
        (): &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl GlobalDispatch<ZwpPrimarySelectionDeviceManagerV1, ()> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ZwpPrimarySelectionDeviceManagerV1>,
        (): &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl GlobalDispatch<ExtDataControlManagerV1, ()> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ExtDataControlManagerV1>,
        (): &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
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
        _: &Client,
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
                shell.is_known_now(Device::Control(data.init(id, ())));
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
        let ext_data_control_source_v1::Request::Offer { mime_type } = request else {
            return;
        };
        let given = Source::Control(source.clone());

        if shell.is_put_already(&given) {
            source.post_error(
                ext_data_control_source_v1::Error::InvalidOffer,
                "the source is in use already",
            );
        } else {
            shell.clipboard.may_give(&given, mime_type);
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, source: &ExtDataControlSourceV1, (): &()) {
        shell.is_given_no_more(&Source::Control(source.clone()));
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
        _: &Client,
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

        if source
            .as_ref()
            .is_some_and(|source| shell.is_put_already(source))
        {
            device.post_error(
                ext_data_control_device_v1::Error::UsedSource,
                "the source is in use already",
            );
        } else {
            shell.put_on(shelf, source);
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, device: &ExtDataControlDeviceV1, (): &()) {
        let device = Device::Control(device.clone());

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
        _: &mut Self,
        _: &Client,
        _: &ExtDataControlOfferV1,
        request: ext_data_control_offer_v1::Request,
        source: &Source,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let ext_data_control_offer_v1::Request::Receive { mime_type, fd } = request {
            source.send(mime_type, fd.as_fd());
        }
    }
}
