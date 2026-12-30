use std::{
    fs::File,
    io,
    os::{fd::AsFd, unix::fs::FileExt},
    thread,
};

use rustix::fs::{MemfdFlags, memfd_create};
use vde_core::Pixels;
use vde_protocol::client::{
    vde_icons_v1::{self, VdeIconsV1},
    vde_shell_v1::VdeShellV1,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{
    Result,
    hearing::{Offers, Queue},
    summons::Reached,
};

#[derive(Clone, Debug)]
pub struct IconsLookElse {
    raw: VdeIconsV1,
    connection: Connection,
}

#[derive(Debug)]
pub struct IconsWanted {
    queue: Queue<Heard>,
    raw: VdeIconsV1,
}

type Finds = Box<dyn FnMut(&str, u32) -> Option<Pixels> + Send>;

struct Heard {
    finds: Finds,
}

impl IconsLookElse {
    pub fn say(&self) {
        self.raw.forget();

        let _ = self.connection.flush();
    }
}

impl IconsWanted {
    pub fn watched() -> Result<Self> {
        let Reached { queue, shell, .. } = Reached::new()?;

        let raw = shell.get_icons(&queue.handle(), ());

        shell.destroy();
        Ok(Self { queue, raw })
    }

    pub fn answer(
        mut self,
        finds: impl FnMut(&str, u32) -> Option<Pixels> + Send + 'static,
    ) -> IconsLookElse {
        let look_else = IconsLookElse {
            raw: self.raw,
            connection: self.queue.connection().clone(),
        };
        let mut heard = Heard {
            finds: Box::new(finds),
        };

        thread::spawn(move || while self.queue.hear(&mut heard).is_ok() {});
        look_else
    }
}

fn held(pixels: &Pixels) -> io::Result<File> {
    let memory = File::from(memfd_create("icon", MemfdFlags::CLOEXEC)?);

    memory.write_all_at(&pixels.bytes, 0)?;
    Ok(memory)
}

impl Dispatch<WlRegistry, Offers> for Heard {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &Offers,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Heard: VdeShellV1);

impl Dispatch<VdeIconsV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        raw: &VdeIconsV1,
        event: vde_icons_v1::Event,
        (): &(),
        connection: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let vde_icons_v1::Event::Wanted { app_id, side } = event else {
            return;
        };

        let found = (heard.finds)(&app_id, side)
            .and_then(|pixels| Some((pixels.size, held(&pixels).ok()?)));

        match found {
            Some((size, memory)) => {
                raw.show(app_id, side, size.width, size.height, memory.as_fd());
            }

            None => raw.show_none(app_id, side),
        }

        let _ = connection.flush();
    }
}
