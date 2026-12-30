use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::{self, WlRegistry},
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_dmabuf_feedback_v1::{self, ZwpLinuxDmabufFeedbackV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use crate::{Error, Result, Wire};

#[derive(Debug, Default)]
struct Told {
    main_device: Option<u64>,
}

impl Wire {
    pub fn wait_until_lost(&self) {
        let mut queue = self.connection.new_event_queue::<Told>();

        while queue.blocking_dispatch(&mut Told::default()).is_ok() {}
    }

    pub fn main_device(&self) -> Result<Option<u64>> {
        const TELLS_SINCE: u32 = 4;

        let (globals, mut queue) = registry_queue_init::<Told>(&self.connection)
            .map_err(|source| Error::NoRegistry { source })?;
        let handle = queue.handle();
        let mut told = Told::default();

        let Ok(maker) =
            globals.bind::<ZwpLinuxDmabufV1, _, _>(&handle, TELLS_SINCE..=TELLS_SINCE, ())
        else {
            return Ok(None);
        };
        let feedback = maker.get_default_feedback(&handle, ());

        queue
            .roundtrip(&mut told)
            .map_err(|source| Error::NotUnderstood {
                source: Box::new(source),
            })?;
        feedback.destroy();
        maker.destroy();
        Ok(told.main_device)
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Told {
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

delegate_noop!(Told: ignore ZwpLinuxDmabufV1);

impl Dispatch<ZwpLinuxDmabufFeedbackV1, ()> for Told {
    fn event(
        told: &mut Self,
        _: &ZwpLinuxDmabufFeedbackV1,
        event: zwp_linux_dmabuf_feedback_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_linux_dmabuf_feedback_v1::Event::MainDevice { device } = event {
            told.main_device = device.try_into().ok().map(u64::from_ne_bytes);
        }
    }
}
