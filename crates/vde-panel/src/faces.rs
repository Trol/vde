use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use vde_core::Picture;
use vde_programs::{Entry, Shelf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    pub entry: Option<Entry>,
    pub picture: Option<Picture>,
}

#[derive(Debug)]
pub struct Faces {
    known: HashMap<String, Known>,
    asks: Sender<String>,
}

impl Known {
    pub fn name(&self) -> Option<&str> {
        Some(self.entry.as_ref()?.name.as_str())
    }
}

impl Faces {
    pub fn found_by(
        theme: Option<String>,
        is_dark: bool,
        told: impl Fn(String, Known) -> bool + Send + 'static,
    ) -> Self {
        let (asks, asked) = channel();

        thread::spawn(move || look_up(&asked, theme.as_deref(), is_dark, told));

        Self {
            known: HashMap::new(),
            asks,
        }
    }

    pub fn of(&self, program: &str) -> Option<&Known> {
        self.known.get(program)
    }

    pub fn id_of<'a>(&'a self, program: &'a str) -> &'a str {
        self.of(program)
            .and_then(|known| known.entry.as_ref())
            .map_or(program, |entry| entry.id.as_str())
    }

    pub fn look_for<'a>(&mut self, programs: impl IntoIterator<Item = &'a str>) {
        for program in programs {
            if !program.is_empty() && !self.known.contains_key(program) {
                self.known.insert(program.to_owned(), Known::default());
                let _ = self.asks.send(program.to_owned());
            }
        }
    }

    pub fn learn(&mut self, program: String, known: Known) {
        self.known.insert(program, known);
    }
}

fn look_up(
    asked: &Receiver<String>,
    theme: Option<&str>,
    is_dark: bool,
    told: impl Fn(String, Known) -> bool,
) {
    const SIDE: u32 = 64;

    let mut shelf = Shelf::default();
    let mut programs: Vec<Entry> = Vec::new();

    for program in asked {
        if vde_programs::of_a_window(&programs, &program).is_none() {
            programs = vde_programs::all();
        }

        let entry = vde_programs::of_a_window(&programs, &program).cloned();
        let icon = entry
            .as_ref()
            .and_then(|entry| entry.icon.as_deref())
            .unwrap_or(&program);
        let picture = shelf.icons(theme, is_dark).drawn(icon, SIDE);

        if !told(program, Known { entry, picture }) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, time::Duration};

    use super::{Faces, Known};

    #[test]
    fn a_program_is_looked_up_once() {
        const PATIENCE: Duration = Duration::from_secs(10);

        let (sender, told) = channel();
        let mut faces = Faces::found_by(None, true, move |program, known| {
            sender.send((program, known)).is_ok()
        });

        faces.look_for(["no.such.program", "", "no.such.program"]);

        let (program, known) = told.recv_timeout(PATIENCE).unwrap();

        assert_eq!(
            (program.as_str(), &known),
            ("no.such.program", &Known::default())
        );
        faces.learn(program, known);
        faces.look_for(["no.such.program"]);
        assert!(told.recv_timeout(Duration::from_millis(50)).is_err());
        assert_eq!(faces.id_of("no.such.program"), "no.such.program");
    }
}
