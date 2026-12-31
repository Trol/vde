use std::sync::{Arc, OnceLock};

use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop, protocol::wl_surface::WlSurface,
};
use wayland_protocols::xdg::foreign::zv2::client::{
    zxdg_exported_v2::{self, ZxdgExportedV2},
    zxdg_exporter_v2::ZxdgExporterV2,
};

use crate::{hearing::Globals, state::State};

#[derive(Clone, Debug, Default)]
pub struct Nameplate(Arc<OnceLock<String>>);

impl Nameplate {
    pub(crate) fn on(surface: &WlSurface, globals: &Globals, queue: &QueueHandle<State>) -> Self {
        let plate = Self::default();

        if let Ok(exporter) = globals.bind::<ZxdgExporterV2, _, _>(queue, 1..=1, ()) {
            exporter.export_toplevel(surface, queue, plate.clone());
            exporter.destroy();
        }

        plate
    }

    pub fn name(&self) -> Option<String> {
        self.0.get().cloned()
    }
}

impl Dispatch<ZxdgExportedV2, Nameplate> for State {
    fn event(
        _: &mut Self,
        _: &ZxdgExportedV2,
        event: zxdg_exported_v2::Event,
        plate: &Nameplate,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zxdg_exported_v2::Event::Handle { handle } = event {
            let _ = plate.0.set(handle);
        }
    }
}

delegate_noop!(State: ZxdgExporterV2);
