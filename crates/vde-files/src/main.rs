mod error;
mod folder;

use std::{env, path::PathBuf, process::ExitCode};

use vde_toolkit::{App, Element};

use crate::{
    error::{Error, Result},
    folder::Folder,
};

struct Files {
    folder: Folder,
    refused: Option<Error>,
}

enum Message {
    Open(PathBuf),
}

impl App for Files {
    type Message = Message;

    fn title(&self) -> String {
        self.folder.path.display().to_string()
    }

    fn view(&self) -> Element<Message> {
        let up = self
            .folder
            .path
            .parent()
            .map(|above| Element::button("Up", Message::Open(above.to_path_buf())));
        let refused = self
            .refused
            .as_ref()
            .map(|error| Element::label(error.to_string()));
        let entries = self.folder.entries.iter().map(|entry| {
            if entry.is_folder {
                Element::button(
                    entry.name.to_string_lossy(),
                    Message::Open(self.folder.path.join(&entry.name)),
                )
            } else {
                Element::label(entry.name.to_string_lossy())
            }
        });

        Element::Column(up.into_iter().chain(refused).chain(entries).collect())
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Open(path) => match Folder::read(path) {
                Ok(folder) => {
                    self.folder = folder;
                    self.refused = None;
                }

                Err(error) => self.refused = Some(error),
            },
        }
    }
}

fn main() -> ExitCode {
    vde_core::outcome("vde-files", done())
}

fn done() -> Result<()> {
    let path = env::args_os()
        .nth(1)
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
        .ok_or(Error::NoHome)?;

    Ok(vde_toolkit::run(Files {
        folder: Folder::read(path)?,
        refused: None,
    })?)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use vde_toolkit::App;

    use super::{Files, Folder, Message};

    #[test]
    fn a_folder_that_cannot_be_read_leaves_the_one_shown() {
        let mut files = Files {
            folder: Folder::read(PathBuf::from("/")).unwrap(),
            refused: None,
        };

        files.update(Message::Open(PathBuf::from("/nonexistent")));

        assert_eq!(files.title(), "/");
        assert!(files.refused.is_some());

        files.update(Message::Open(PathBuf::from("/usr")));

        assert_eq!(files.title(), "/usr");
        assert!(files.refused.is_none());
    }
}
