use std::collections::HashSet;

use vde_protocol::server::vde_asked_keys_v1::{self, VdeAskedKeysV1};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, backend::ClientId};

use super::Shell;

type Asked = (String, String);

#[derive(Debug)]
pub struct AskedKeys {
    raw: VdeAskedKeysV1,
    listening: HashSet<Asked>,
    held: Vec<Asked>,
}

impl AskedKeys {
    pub fn told_to(raw: VdeAskedKeysV1) -> Self {
        Self {
            raw,
            listening: HashSet::new(),
            held: Vec::new(),
        }
    }
}

impl Shell {
    pub fn strikes_for(&mut self, program: &str, id: &str, is_pressed: bool) -> bool {
        let time = self.now.as_millis() as u32;
        let Some(keys) = &mut self.asked_keys else {
            return false;
        };
        let asked = (program.to_owned(), id.to_owned());

        if is_pressed {
            if !keys.listening.contains(&asked) {
                return false;
            }

            keys.raw.struck(
                asked.0.clone(),
                asked.1.clone(),
                1,
                time,
                self.tokens.give(true),
            );
            keys.held.push(asked);
            return true;
        }

        let Some(at) = keys.held.iter().position(|held| *held == asked) else {
            return false;
        };

        keys.held.remove(at);
        keys.raw.struck(asked.0, asked.1, 0, time, String::new());
        true
    }

    pub(super) fn let_go_of_asked_keys(&mut self) {
        let time = self.now.as_millis() as u32;

        if let Some(keys) = &mut self.asked_keys {
            for (program, id) in keys.held.drain(..) {
                keys.raw.struck(program, id, 0, time, String::new());
            }
        }
    }
}

impl Dispatch<VdeAskedKeysV1, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        raw: &VdeAskedKeysV1,
        request: vde_asked_keys_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let Some(keys) = shell.asked_keys.as_mut().filter(|keys| keys.raw == *raw) else {
            return;
        };

        match request {
            vde_asked_keys_v1::Request::Listens { program, id } => {
                keys.listening.insert((program, id));
            }

            vde_asked_keys_v1::Request::ListensNoMore { program } => {
                keys.listening
                    .retain(|(listening, _)| *listening != program);
                keys.held.retain(|(holding, _)| *holding != program);
            }

            _ => {}
        }
    }

    fn destroyed(shell: &mut Self, _: ClientId, raw: &VdeAskedKeysV1, (): &()) {
        shell.asked_keys.take_if(|keys| keys.raw == *raw);
    }
}
