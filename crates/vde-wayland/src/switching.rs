use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use vde_protocol::client::{
    vde_shell_v1::VdeShellV1,
    vde_switching_v1::{self, VdeSwitchingV1},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, delegate_noop,
    globals::GlobalListContents,
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{Error, Result, summons::Reached};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToSwitchTo {
    pub title: String,
    pub app_id: String,
}

#[derive(Debug)]
pub struct Switching {
    pub windows: Vec<ToSwitchTo>,
    pub steps: Receiver<usize>,
}

#[derive(Debug)]
pub struct Switches {
    queue: EventQueue<Heard>,
}

struct Heard {
    begins: Box<dyn Fn(Switching) + Send>,
    windows: Vec<ToSwitchTo>,
    steps: Option<Sender<usize>>,
}

impl Switches {
    pub fn watched() -> Result<Self> {
        let Reached { queue, shell, .. } = Reached::new()?;

        shell.get_switching(&queue.handle(), ());
        shell.destroy();
        Ok(Self { queue })
    }

    pub fn tell(mut self, begins: impl Fn(Switching) + Send + 'static) {
        let mut heard = Heard {
            begins: Box::new(begins),
            windows: Vec::new(),
            steps: None,
        };

        thread::spawn(move || {
            while self
                .queue
                .blocking_dispatch(&mut heard)
                .map_err(|source| Error::NotUnderstood {
                    source: Box::new(source),
                })
                .is_ok()
            {}
        });
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Heard {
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

delegate_noop!(Heard: VdeShellV1);

impl Dispatch<VdeSwitchingV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &VdeSwitchingV1,
        event: vde_switching_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            vde_switching_v1::Event::Window { title, app_id } => {
                heard.windows.push(ToSwitchTo { title, app_id });
            }

            vde_switching_v1::Event::Begins => {
                let (steps, taken) = channel();

                heard.steps = Some(steps);
                (heard.begins)(Switching {
                    windows: std::mem::take(&mut heard.windows),
                    steps: taken,
                });
            }

            vde_switching_v1::Event::Chosen { window } => {
                if let Some(steps) = &heard.steps {
                    let _ = steps.send(window as usize);
                }
            }

            vde_switching_v1::Event::Ends => heard.steps = None,
            _ => {}
        }
    }
}
