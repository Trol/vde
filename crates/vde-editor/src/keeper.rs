use std::{
    iter,
    path::PathBuf,
    sync::mpsc::{Sender, channel},
    thread,
};

use vde_toolkit::{
    config::{self, Settings},
    syntax::Language,
};

use crate::{recent::Recent, remembered::Remembered};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Keep {
    Settings(config::Editor),
    Language {
        path: PathBuf,
        language: Option<Language>,
    },
    Opened {
        path: PathBuf,
        at: i64,
    },
}

#[derive(Debug)]
pub struct Keeper(Sender<Keep>);

impl Keeper {
    pub fn started(
        remembered_at: Option<PathBuf>,
        recent_at: Option<PathBuf>,
        failed: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (chosen, to_keep) = channel::<Keep>();

        thread::spawn(move || {
            while let Ok(first) = to_keep.recv() {
                let mut editor = None;

                for keep in iter::once(first).chain(to_keep.try_iter()) {
                    match keep {
                        Keep::Settings(latest) => editor = Some(latest),

                        Keep::Language { path, language } => {
                            let Some(place) = &remembered_at else {
                                continue;
                            };
                            let mut remembered = Remembered::load_from(place);

                            remembered.remember(&path, language);

                            if let Err(error) = remembered.save_to(place) {
                                failed(format!("The language was not kept: {error}"));
                            }
                        }

                        Keep::Opened { path, at } => {
                            let Some(place) = &recent_at else {
                                continue;
                            };
                            let mut recent = Recent::load_from(place);

                            recent.add(&path, at);

                            if let Err(error) = recent.save_to(place) {
                                failed(format!("The recent files were not kept: {error}"));
                            }
                        }
                    }
                }

                let kept =
                    editor.map(|editor| Settings::change(|settings| settings.editor = editor));

                if let Some(Err(error)) = kept {
                    failed(format!("This was not kept: {error}"));
                }
            }
        });

        Self(chosen)
    }

    #[cfg(test)]
    pub const fn over(sender: Sender<Keep>) -> Self {
        Self(sender)
    }

    pub fn keep(&self, keep: Keep) -> bool {
        self.0.send(keep).is_ok()
    }
}
