use std::collections::VecDeque;

use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_callback::{self, WlCallback},
        wl_output::WlOutput,
        wl_registry::{self, WlRegistry},
    },
};

use crate::{Error, Result, Screen, Wire};

#[derive(Debug, Default)]
struct Told {
    screens: VecDeque<Screen>,
    is_over: bool,
}

pub struct ScreensToCome {
    queue: EventQueue<Told>,
    told: Told,
}

pub struct Enough {
    connection: Connection,
    handle: QueueHandle<Told>,
}

impl Wire {
    pub fn screens_to_come(&self) -> Result<(ScreensToCome, Enough)> {
        let (globals, queue) = registry_queue_init::<Told>(&self.connection)
            .map_err(|source| Error::NoRegistry { source })?;
        let screens = globals.contents().with_list(|offered| {
            offered
                .iter()
                .filter(|global| global.interface == WlOutput::interface().name)
                .map(|global| Screen(global.name))
                .collect()
        });
        let enough = Enough {
            connection: self.connection.clone(),
            handle: queue.handle(),
        };

        Ok((
            ScreensToCome {
                queue,
                told: Told {
                    screens,
                    is_over: false,
                },
            },
            enough,
        ))
    }
}

impl Iterator for ScreensToCome {
    type Item = Screen;

    fn next(&mut self) -> Option<Screen> {
        loop {
            if self.told.is_over {
                return None;
            }

            if let Some(screen) = self.told.screens.pop_front() {
                return Some(screen);
            }

            self.queue.blocking_dispatch(&mut self.told).ok()?;
        }
    }
}

impl Drop for Enough {
    fn drop(&mut self) {
        self.connection.display().sync(&self.handle, ());

        let _ = self.connection.flush();
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Told {
    fn event(
        told: &mut Self,
        _: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name, interface, ..
            } if interface == WlOutput::interface().name => {
                told.screens.push_back(Screen(name));
            }

            wl_registry::Event::GlobalRemove { name } => {
                told.screens.retain(|screen| *screen != Screen(name));
            }

            _ => {}
        }
    }
}

impl Dispatch<WlCallback, ()> for Told {
    fn event(
        told: &mut Self,
        _: &WlCallback,
        _: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        told.is_over = true;
    }
}
