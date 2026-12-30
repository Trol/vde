use vde_protocol::client::{vde_awake_v1::VdeAwakeV1, vde_shell_v1::VdeShellV1};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, delegate_noop,
    globals::GlobalListContents,
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{Result, summons::Reached};

#[derive(Debug)]
pub struct Awake {
    queue: EventQueue<Nothing>,
    held: VdeAwakeV1,
}

#[derive(Debug)]
struct Nothing;

impl Awake {
    pub fn kept(program: &str) -> Result<Self> {
        let Reached { queue, shell, .. } = Reached::new()?;
        let held = shell.keep_awake(program.to_owned(), &queue.handle(), ());
        let mut awake = Self { queue, held };

        shell.destroy();
        awake.is_still_kept();
        Ok(awake)
    }

    pub fn is_still_kept(&mut self) -> bool {
        self.queue.roundtrip(&mut Nothing).is_ok()
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.held.destroy();
        let _ = self.queue.flush();
    }
}

pub fn lock_the_session() -> Result<()> {
    let Reached {
        mut queue, shell, ..
    } = Reached::<Nothing>::new()?;

    shell.lock();
    shell.destroy();
    let _ = queue.roundtrip(&mut Nothing);
    Ok(())
}

impl Dispatch<WlRegistry, GlobalListContents> for Nothing {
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

delegate_noop!(Nothing: VdeShellV1);
delegate_noop!(Nothing: VdeAwakeV1);
