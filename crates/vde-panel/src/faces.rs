use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use vde_core::Picture;
use vde_programs::{Entry, Icons};

#[derive(Debug)]
pub struct Faces {
    known: HashMap<String, Option<Picture>>,
    asks: Sender<String>,
}

impl Faces {
    pub fn found_by(
        is_dark: bool,
        told: impl Fn(String, Option<Picture>) -> bool + Send + 'static,
    ) -> Self {
        let (asks, asked) = channel();

        thread::spawn(move || look_up(&asked, is_dark, told));

        Self {
            known: HashMap::new(),
            asks,
        }
    }

    pub fn of(&self, app_id: &str) -> Option<Picture> {
        self.known.get(app_id).cloned().flatten()
    }

    pub fn look_for<'a>(&mut self, app_ids: impl IntoIterator<Item = &'a str>) {
        for app_id in app_ids {
            if !app_id.is_empty() && !self.known.contains_key(app_id) {
                self.known.insert(app_id.to_owned(), None);
                let _ = self.asks.send(app_id.to_owned());
            }
        }
    }

    pub fn learn(&mut self, app_id: String, face: Option<Picture>) {
        self.known.insert(app_id, face);
    }
}

fn look_up(
    asked: &Receiver<String>,
    is_dark: bool,
    told: impl Fn(String, Option<Picture>) -> bool,
) {
    const SIDE: u32 = 48;

    let mut icons = Icons::here(is_dark);
    let mut programs: Vec<Entry> = Vec::new();

    for app_id in asked {
        if vde_programs::of_a_window(&programs, &app_id).is_none() {
            programs = vde_programs::all();
        }

        let icon = vde_programs::of_a_window(&programs, &app_id)
            .and_then(|entry| entry.icon.as_deref())
            .unwrap_or(&app_id);
        let face = icons.drawn(icon, SIDE);

        if !told(app_id, face) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, time::Duration};

    use super::Faces;

    #[test]
    fn a_program_is_looked_up_once() {
        const PATIENCE: Duration = Duration::from_secs(10);

        let (sender, told) = channel();
        let mut faces = Faces::found_by(true, move |app_id, face| {
            sender.send((app_id, face)).is_ok()
        });

        faces.look_for(["no.such.program", "", "no.such.program"]);

        let (app_id, face) = told.recv_timeout(PATIENCE).unwrap();

        assert_eq!((app_id.as_str(), &face), ("no.such.program", &None));
        faces.learn(app_id, face);
        faces.look_for(["no.such.program"]);
        assert!(told.recv_timeout(Duration::from_millis(50)).is_err());
        assert_eq!(faces.of("no.such.program"), None);
    }
}
