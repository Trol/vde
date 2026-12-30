use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_output::{self, WlOutput},
        wl_registry::{self, WlRegistry},
    },
};

use crate::{Error, Result};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenHere {
    pub name: String,
    pub model: String,
}

#[derive(Debug, Default)]
struct Told {
    screens: Vec<ScreenHere>,
}

pub fn screens_here() -> Result<Vec<ScreenHere>> {
    const NAMED_SINCE: u32 = 4;

    let connection =
        Connection::connect_to_env().map_err(|source| Error::NoCompositor { source })?;
    let (globals, mut queue) =
        registry_queue_init::<Told>(&connection).map_err(|source| Error::NoRegistry { source })?;
    let handle = queue.handle();
    let mut told = Told::default();

    globals.contents().with_list(|offered| {
        let outputs = offered.iter().filter(|global| {
            global.interface == WlOutput::interface().name && global.version >= NAMED_SINCE
        });

        for output in outputs {
            globals.registry().bind::<WlOutput, _, _>(
                output.name,
                NAMED_SINCE,
                &handle,
                told.screens.len(),
            );
            told.screens.push(ScreenHere::default());
        }
    });

    queue
        .roundtrip(&mut told)
        .map_err(|source| Error::NotUnderstood {
            source: Box::new(source),
        })?;
    Ok(told.screens)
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

impl Dispatch<WlOutput, usize> for Told {
    fn event(
        told: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        at: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(screen) = told.screens.get_mut(*at) else {
            return;
        };

        match event {
            wl_output::Event::Name { name } => screen.name = name,
            wl_output::Event::Geometry { model, .. } => screen.model = model,
            _ => {}
        }
    }
}
