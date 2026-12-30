use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::{Event, WlRegistry},
};

use crate::error::{Error, Result};

pub const NEEDED: [&str; 5] = [
    "wl_compositor",
    "wp_fractional_scale_manager_v1",
    "wp_linux_drm_syncobj_manager_v1",
    "xdg_wm_base",
    "zwp_linux_dmabuf_v1",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub interface: String,
    pub version: u32,
}

pub struct Wire {
    offered: Vec<Offered>,
}

impl Wire {
    pub fn reached() -> Result<Self> {
        let connection =
            Connection::connect_to_env().map_err(|source| Error::NotReached { source })?;
        let (globals, _queue) = registry_queue_init::<Listening>(&connection)
            .map_err(|source| Error::NotAnswered { source })?;

        let offered = globals.contents().with_list(|list| {
            list.iter()
                .map(|global| Offered {
                    interface: global.interface.clone(),
                    version: global.version,
                })
                .collect()
        });

        Ok(Self { offered })
    }

    pub fn missing(&self) -> Vec<&'static str> {
        missing_from(&self.offered)
    }
}

fn missing_from(offered: &[Offered]) -> Vec<&'static str> {
    NEEDED
        .into_iter()
        .filter(|needed| !offered.iter().any(|offered| offered.interface == *needed))
        .collect()
}

struct Listening;

impl Dispatch<WlRegistry, GlobalListContents> for Listening {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::{NEEDED, Offered, missing_from};

    #[test]
    fn what_the_compositor_does_not_offer_is_named() {
        let (last, rest) = NEEDED.split_last().unwrap();
        let offered: Vec<Offered> = rest
            .iter()
            .map(|interface| Offered {
                interface: (*interface).to_owned(),
                version: 1,
            })
            .collect();

        assert_eq!(missing_from(&offered), [*last]);
    }
}
