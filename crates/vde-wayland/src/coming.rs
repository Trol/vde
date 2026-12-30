use std::collections::VecDeque;

use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_callback::{self, WlCallback},
        wl_output::{self, WlOutput},
        wl_registry::{self, WlRegistry},
    },
};

use crate::{Error, Result, Screen, Wire};

const NAMED_SINCE: u32 = 4;

#[derive(Debug, Default)]
struct Named {
    screens: Vec<(String, Screen)>,
}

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
    pub fn screen_named(&self, name: &str) -> Option<Screen> {
        self.named_screens()
            .into_iter()
            .find_map(|(known, screen)| (known == name).then_some(screen))
    }

    pub fn name_of(&self, screen: Screen) -> Option<String> {
        self.named_screens()
            .into_iter()
            .find_map(|(name, known)| (known == screen).then_some(name))
    }

    fn named_screens(&self) -> Vec<(String, Screen)> {
        self.asked_for_their_names().unwrap_or_default()
    }

    fn asked_for_their_names(&self) -> Option<Vec<(String, Screen)>> {
        let (globals, mut queue) = registry_queue_init::<Named>(&self.connection).ok()?;
        let handle = queue.handle();
        let offered = globals.contents().clone_list();
        let outputs: Vec<WlOutput> = offered
            .iter()
            .filter(|global| {
                global.interface == WlOutput::interface().name && global.version >= NAMED_SINCE
            })
            .map(|global| {
                globals
                    .registry()
                    .bind(global.name, NAMED_SINCE, &handle, Screen(global.name))
            })
            .collect();
        let mut named = Named::default();

        queue.roundtrip(&mut named).ok()?;

        for output in outputs {
            output.release();
        }

        let _ = self.connection.flush();

        Some(named.screens)
    }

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

impl Dispatch<WlRegistry, GlobalListContents> for Named {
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

impl Dispatch<WlOutput, Screen> for Named {
    fn event(
        named: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        screen: &Screen,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            named.screens.push((name, *screen));
        }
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
