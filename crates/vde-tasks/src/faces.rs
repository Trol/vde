use std::collections::HashMap;

use vde_core::Picture;
use vde_programs::{Dress, Entry, Shelf, of_a_window};

use crate::{
    roster::{Group, Key, Task, numbers_of},
    words,
};

type Face = (String, Option<Picture>);

#[derive(Default)]
pub struct Faces {
    pub entries: Vec<Entry>,
    dress: Dress,
    shelf: Shelf,
    known: HashMap<Key, Face>,
}

impl Faces {
    pub fn are_dressed(&mut self, dress: Dress) {
        if self.dress != dress {
            self.dress = dress;
            self.known.clear();
        }
    }

    pub fn learn_the_programs(&mut self) {
        self.entries = vde_programs::all();
        self.known.clear();
    }

    pub fn task(&mut self, group: Group) -> Task {
        let (name, picture) = self.of(&group);

        Task {
            key: group.key,
            name,
            picture,
            numbers: numbers_of(&group.processes),
            panes: group.panes,
            processes: group.processes,
        }
    }

    fn of(&mut self, group: &Group) -> Face {
        if let Some(face) = self.known.get(&group.key) {
            return face.clone();
        }

        let face = match &group.key {
            Key::Desktop => (words::desktop().to_owned(), None),
            Key::System => (words::system().to_owned(), None),
            Key::Program(id) => self.of_a_program(id, group),
        };

        self.known.insert(group.key.clone(), face.clone());
        face
    }

    fn of_a_program(&mut self, id: &str, group: &Group) -> Face {
        const SIDE: u32 = 64;

        let entry = of_a_window(&self.entries, id);
        let name = entry.map_or_else(|| said_by(id, group), |entry| entry.name.clone());
        let icon = entry
            .and_then(|entry| entry.icon.clone())
            .unwrap_or_else(|| id.to_owned());
        let picture = self.shelf.icons(&self.dress).drawn(&icon, SIDE);

        (name, picture)
    }
}

fn said_by(id: &str, group: &Group) -> String {
    let last = id.rsplit('.').next().unwrap_or_default().trim();

    if !last.is_empty() {
        return last.to_owned();
    }

    let title = group.panes.first().map(|pane| pane.title.trim());

    title
        .filter(|title| !title.is_empty())
        .unwrap_or(words::a_program())
        .to_owned()
}
