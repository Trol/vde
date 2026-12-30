use std::{fs::File, io::Write, thread};

use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1,
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};

use crate::{Error, Result, Wire};

#[derive(Debug)]
struct Kept {
    kinds: Vec<(String, Vec<u8>)>,
    is_replaced: bool,
}

impl Wire {
    pub fn keep_in_the_clipboard(&self, kinds: Vec<(String, Vec<u8>)>) -> Result<()> {
        let (globals, mut queue) = registry_queue_init::<Kept>(&self.connection)
            .map_err(|source| Error::NoRegistry { source })?;
        let handle = queue.handle();
        let manager: ExtDataControlManagerV1 =
            globals
                .bind(&handle, 1..=1, ())
                .map_err(|_| Error::NotOffered {
                    interface: ExtDataControlManagerV1::interface().name,
                })?;
        let seat: WlSeat = globals
            .bind(&handle, 1..=1, ())
            .map_err(|_| Error::NotOffered {
                interface: WlSeat::interface().name,
            })?;
        let source = manager.create_data_source(&handle, ());

        for (kind, _) in &kinds {
            source.offer(kind.clone());
        }

        manager
            .get_data_device(&seat, &handle, ())
            .set_selection(Some(&source));

        let mut kept = Kept {
            kinds,
            is_replaced: false,
        };

        while !kept.is_replaced {
            queue
                .blocking_dispatch(&mut kept)
                .map_err(|source| Error::NotUnderstood {
                    source: Box::new(source),
                })?;
        }

        Ok(())
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Kept {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlSourceV1, ()> for Kept {
    fn event(
        kept: &mut Self,
        _: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd } => {
                let asked = kept.kinds.iter().find(|(kind, _)| *kind == mime_type);

                if let Some((_, bytes)) = asked {
                    let bytes = bytes.clone();

                    thread::spawn(move || {
                        let _ = File::from(fd).write_all(&bytes);
                    });
                }
            }

            ext_data_control_source_v1::Event::Cancelled => kept.is_replaced = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for Kept {
    fn event(
        kept: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_data_control_device_v1::Event::Finished = event {
            kept.is_replaced = true;
        }
    }

    event_created_child!(Kept, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

delegate_noop!(Kept: ExtDataControlManagerV1);
delegate_noop!(Kept: ignore ExtDataControlOfferV1);
delegate_noop!(Kept: ignore WlSeat);
