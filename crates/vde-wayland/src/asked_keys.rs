use vde_protocol::client::{
    vde_asked_keys_v1::{self, VdeAskedKeysV1},
    vde_shell_v1::VdeShellV1,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{
    Error, Result,
    hearing::{Offers, Queue},
    summons::Reached,
};

#[derive(Clone, Debug)]
pub struct Listening {
    raw: VdeAskedKeysV1,
    connection: Connection,
}

#[derive(Debug)]
pub struct AskedKeys {
    queue: Queue<Told>,
    told: Told,
    listening: Listening,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedKey {
    pub program: String,
    pub id: String,
    pub is_pressed: bool,
    pub time: u32,
    pub token: Option<String>,
}

#[derive(Debug, Default)]
struct Told(Vec<AskedKey>);

impl Listening {
    pub fn listens(&self, program: &str, id: &str) {
        self.raw.listens(program.to_owned(), id.to_owned());

        let _ = self.connection.flush();
    }

    pub fn listens_no_more(&self, program: &str) {
        self.raw.listens_no_more(program.to_owned());

        let _ = self.connection.flush();
    }
}

impl AskedKeys {
    pub fn heard() -> Result<Self> {
        let Reached {
            queue,
            shell,
            connection,
        } = Reached::new()?;

        let raw = shell.get_asked_keys(&queue.handle(), ());

        shell.destroy();

        Ok(Self {
            queue,
            told: Told::default(),
            listening: Listening { raw, connection },
        })
    }

    pub fn listening(&self) -> Listening {
        self.listening.clone()
    }

    pub fn wait(&mut self) -> Result<Vec<AskedKey>> {
        while self.told.0.is_empty() {
            self.queue
                .hear(&mut self.told)
                .map_err(|source| Error::NotUnderstood {
                    source: Box::new(source),
                })?;
        }

        Ok(std::mem::take(&mut self.told.0))
    }
}

impl Dispatch<WlRegistry, Offers> for Told {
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

delegate_noop!(Told: VdeShellV1);

impl Dispatch<VdeAskedKeysV1, ()> for Told {
    fn event(
        told: &mut Self,
        _: &VdeAskedKeysV1,
        event: vde_asked_keys_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let vde_asked_keys_v1::Event::Struck {
            program,
            id,
            is_pressed,
            time,
            token,
        } = event
        {
            told.0.push(AskedKey {
                program,
                id,
                is_pressed: is_pressed != 0,
                time,
                token: (!token.is_empty()).then_some(token),
            });
        }
    }
}
