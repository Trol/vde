use std::{collections::HashMap, os::fd::AsFd};

use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    backend::ClientId,
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{self, WlDataDeviceManager},
        wl_data_offer::{self, WlDataOffer},
        wl_data_source::{self, WlDataSource},
    },
};

use super::Shell;

#[derive(Default)]
pub struct Clipboard {
    devices: Vec<WlDataDevice>,
    kinds: HashMap<WlDataSource, Vec<String>>,
    copied: Option<WlDataSource>,
}

impl Shell {
    pub(super) fn offer_what_was_copied(&self) {
        let Some(focused) = self.seat.typed_into.and_then(|id| self.surfaces.get(&id)) else {
            return;
        };

        for device in &self.clipboard.devices {
            if device.id().same_client_as(&focused.raw.id()) {
                self.offer_to(device);
            }
        }
    }

    fn offer_to(&self, device: &WlDataDevice) {
        let offered = self.clipboard.copied.as_ref().and_then(|copied| {
            let offer = device
                .client()?
                .create_resource::<WlDataOffer, _, Self>(
                    &self.handle,
                    device.version(),
                    copied.clone(),
                )
                .ok()?;

            Some((offer, self.clipboard.kinds.get(copied)?))
        });

        let Some((offer, kinds)) = offered else {
            device.selection(None);
            return;
        };

        device.data_offer(&offer);

        for kind in kinds {
            offer.offer(kind.clone());
        }

        device.selection(Some(&offer));
    }

    fn copy(&mut self, source: Option<WlDataSource>) {
        let before = std::mem::replace(&mut self.clipboard.copied, source);

        if let Some(before) = before.filter(|before| Some(before) != self.clipboard.copied.as_ref())
        {
            before.cancelled();
        }

        self.offer_what_was_copied();
    }

    fn is_typed_into(&self, device: &WlDataDevice) -> bool {
        self.seat
            .typed_into
            .and_then(|id| self.surfaces.get(&id))
            .is_some_and(|surface| surface.raw.id().same_client_as(&device.id()))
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
                let source = data.init(id, ());

                shell.clipboard.kinds.insert(source, Vec::new());
            }

            wl_data_device_manager::Request::GetDataDevice { id, .. } => {
                let device = data.init(id, ());

                if shell.is_typed_into(&device) {
                    shell.offer_to(&device);
                }

                shell.clipboard.devices.push(device);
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
        if let wl_data_source::Request::Offer { mime_type } = request
            && let Some(kinds) = shell.clipboard.kinds.get_mut(source)
        {
            kinds.push(mime_type);
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, source: &WlDataSource, (): &()) {
        shell.clipboard.kinds.remove(source);

        if shell.clipboard.copied.as_ref() == Some(source) {
            shell.clipboard.copied = None;
            shell.offer_what_was_copied();
        }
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
                if shell.is_typed_into(device) {
                    shell.copy(source);
                } else if let Some(source) = source {
                    source.cancelled();
                }
            }

            wl_data_device::Request::StartDrag {
                source: Some(source),
                ..
            } => source.cancelled(),
            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, device: &WlDataDevice, (): &()) {
        shell.clipboard.devices.retain(|known| known != device);
    }
}

impl Dispatch<WlDataOffer, WlDataSource> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlDataOffer,
        request: wl_data_offer::Request,
        source: &WlDataSource,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let wl_data_offer::Request::Receive { mime_type, fd } = request {
            source.send(mime_type, fd.as_fd());
        }
    }
}
