mod error;
mod folder;

use std::{collections::HashMap, env, path::PathBuf, process::ExitCode, rc::Rc};

use vde_core::{Chord, Key, Modifiers};
use vde_toolkit::{
    App, Command, Desk, Element, Item, TabAsked, Tone,
    widgets::{Entry, Icon, Pane, Tab, TabId, Tabs},
};

use crate::{
    error::{Error, Result},
    folder::Folder,
};

struct Files {
    tabs: Tabs,
    folders: HashMap<TabId, Folder>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Message {
    Open(PathBuf),
    OpenInATab(PathBuf),
    Up,
    CopyThePath(PathBuf),
    NewTab,
    CloseTheTab,
    NextTab,
    PreviousTab,
}

impl Files {
    fn new(folder: Folder) -> Self {
        let tabs = Tabs::with(tab_of(&folder));

        Self {
            folders: HashMap::from([(tabs.focused().id, folder)]),
            tabs,
        }
    }

    fn folder(&self) -> &Folder {
        &self.folders[&self.tabs.focused().id]
    }

    fn open(&mut self, path: PathBuf, desk: &mut Desk<Message>) {
        match Folder::read(path) {
            Ok(folder) => {
                let tab = self.tabs.focused_mut();

                tab.rename(&folder.name());
                self.folders.insert(tab.id, folder);
            }

            Err(error) => desk.say(told(&error)),
        }
    }

    fn open_in_a_tab(&mut self, path: PathBuf, desk: &mut Desk<Message>) {
        match Folder::read(path) {
            Ok(folder) => {
                let tab = self.tabs.open_beside_the_focused(tab_of(&folder));

                self.folders.insert(tab, folder);
            }

            Err(error) => desk.say(told(&error)),
        }
    }

    fn close(&mut self, tab: TabId, desk: &mut Desk<Message>) {
        if self.tabs.open().len() == 1 {
            desk.close();
            return;
        }

        self.tabs.close(tab);
        self.folders.remove(&tab);
    }
}

impl App for Files {
    type Message = Message;

    fn title(&self) -> String {
        self.folder().path.display().to_string()
    }

    fn page(&self) -> String {
        format!("{:?} {}", self.tabs.focused().id, self.title())
    }

    fn view(&self) -> Element<Message> {
        let folder = self.folder();
        let above = folder.path.parent().map(|_| Message::Up);
        let head = Element::row(vec![
            Element::icon(Icon::Up, above),
            Element::heading(folder.path.display().to_string()),
            Element::Spread,
            Element::toned(counted(folder.entries.len()), Tone::Faint),
        ]);
        let entries = folder.entries.iter().map(|entry| {
            let path = folder.path.join(&entry.name);
            let menu = {
                let (path, is_folder) = (path.clone(), entry.is_folder);

                Rc::new(move || menu_of(&path, is_folder))
            };

            Element::Item(Item {
                icon: Some(if entry.is_folder {
                    Icon::Folder
                } else {
                    Icon::File
                }),
                picture: None,
                text: entry.name.to_string_lossy().into_owned(),
                tone: Tone::Plain,
                about: String::new(),
                is_chosen: false,
                means: entry.is_folder.then_some(Message::Open(path)),
                menu: Some(menu),
            })
        });

        Element::column([head].into_iter().chain(entries).collect())
    }

    fn update(&mut self, message: Message, desk: &mut Desk<Message>) {
        match message {
            Message::Open(path) => self.open(path, desk),
            Message::OpenInATab(path) => self.open_in_a_tab(path, desk),
            Message::CopyThePath(path) => desk.copy(path.display().to_string()),
            Message::NewTab => self.open_in_a_tab(self.folder().path.clone(), desk),
            Message::CloseTheTab => self.close(self.tabs.focused().id, desk),
            Message::NextTab => self.tabs.focus_the_next(),
            Message::PreviousTab => self.tabs.focus_the_previous(),

            Message::Up => {
                if let Some(above) = self.folder().path.parent() {
                    self.open(above.to_path_buf(), desk);
                }
            }
        }
    }

    fn commands(&self) -> Vec<Command<Message>> {
        let control = |key| Chord::new(Modifiers::CONTROL, key);

        vec![
            Command::new(Icon::Up, "Go to the folder above", Message::Up)
                .on(Chord::new(Modifiers::ALT, Key::Up)),
            Command::new(Icon::Plus, "New tab", Message::NewTab).on(control(Key::Letter('t'))),
            Command::new(Icon::Close, "Close the tab", Message::CloseTheTab)
                .on(control(Key::Letter('w'))),
            Command::new(Icon::Arrow, "Next tab", Message::NextTab).on(control(Key::PageDown)),
            Command::new(Icon::Left, "Previous tab", Message::PreviousTab).on(control(Key::PageUp)),
            Command::new(
                Icon::Copy,
                "Copy the path of this folder",
                Message::CopyThePath(self.folder().path.clone()),
            ),
        ]
    }

    fn tabs(&self) -> Option<&Tabs> {
        Some(&self.tabs)
    }

    fn tab_asked(&mut self, asked: TabAsked, desk: &mut Desk<Message>) {
        match asked {
            TabAsked::Open => self.update(Message::NewTab, desk),
            TabAsked::Close(tab) => self.close(tab, desk),
            TabAsked::Move(tab, place) => self.tabs.move_to(tab, place),

            TabAsked::Focus(tab) => {
                self.tabs.focus(tab);
            }

            TabAsked::OpenTheSettings | TabAsked::LeaveTheSettings => {}
        }
    }
}

fn menu_of(path: &std::path::Path, is_folder: bool) -> Vec<Vec<Entry<Message>>> {
    let entry = |icon, text: &str, means| Entry {
        means,
        icon,
        text: text.to_owned(),
        about: String::new(),
        chords: Vec::new(),
        marked: None,
    };
    let opened = if is_folder {
        vec![
            entry(Icon::Open, "Open", Message::Open(path.to_path_buf())),
            entry(
                Icon::Plus,
                "Open in a new tab",
                Message::OpenInATab(path.to_path_buf()),
            ),
        ]
    } else {
        Vec::new()
    };

    vec![
        opened,
        vec![entry(
            Icon::Copy,
            "Copy the path",
            Message::CopyThePath(path.to_path_buf()),
        )],
    ]
}

fn tab_of(folder: &Folder) -> Tab {
    let mut tab = Tab::of(Pane::new(String::new()));

    tab.rename(&folder.name());
    tab
}

fn counted(entries: usize) -> String {
    match entries {
        0 => "Empty".to_owned(),
        1 => "1 item".to_owned(),
        entries => format!("{entries} items"),
    }
}

fn told(error: &Error) -> String {
    match std::error::Error::source(error) {
        Some(source) => format!("{error}: {source}"),
        None => error.to_string(),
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

    Ok(vde_toolkit::run(Files::new(Folder::read(path)?))?)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use vde_toolkit::{App, Desk, TabAsked};

    use super::{Files, Folder, Message};

    fn files() -> Files {
        Files::new(Folder::read(PathBuf::from("/")).unwrap())
    }

    #[test]
    fn a_folder_that_cannot_be_read_leaves_the_one_shown() {
        let mut files = files();
        let mut desk = Desk::default();

        files.update(Message::Open(PathBuf::from("/nonexistent")), &mut desk);

        assert_eq!(files.title(), "/");

        files.update(Message::Open(PathBuf::from("/usr")), &mut desk);

        assert_eq!(files.title(), "/usr");

        files.update(Message::Up, &mut desk);

        assert_eq!(files.title(), "/");
    }

    #[test]
    fn every_tab_shows_a_folder_of_its_own() {
        let mut files = files();
        let mut desk = Desk::default();
        let first = files.tabs.focused().id;

        files.update(Message::OpenInATab(PathBuf::from("/usr")), &mut desk);

        assert_eq!(files.title(), "/usr");
        assert_eq!(files.tabs.focused().title(), "usr");

        files.tab_asked(TabAsked::Focus(first), &mut desk);

        assert_eq!(files.title(), "/");

        files.tab_asked(TabAsked::Close(first), &mut desk);

        assert_eq!(files.title(), "/usr");
        assert_eq!(files.folders.len(), 1);
    }
}
