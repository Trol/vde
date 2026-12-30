use std::{
    sync::mpsc::{Sender, channel},
    thread,
};

use vde_toolkit::config::{self, Settings};

#[derive(Debug)]
pub struct Keeper(Sender<config::Editor>);

impl Keeper {
    pub fn started(failed: impl Fn(String) + Send + 'static) -> Self {
        let (chosen, to_keep) = channel::<config::Editor>();

        thread::spawn(move || {
            while let Ok(first) = to_keep.recv() {
                let editor = to_keep.try_iter().last().unwrap_or(first);
                let kept = Settings::change(|settings| settings.editor = editor);

                if let Err(error) = kept {
                    failed(format!("This was not kept: {error}"));
                }
            }
        });

        Self(chosen)
    }

    pub fn keep(&self, editor: config::Editor) -> bool {
        self.0.send(editor).is_ok()
    }
}
