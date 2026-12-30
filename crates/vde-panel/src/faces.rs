use std::{
    collections::HashMap,
    path::PathBuf,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Program(String, Box<Known>),
    Drawing(Drawing, Option<Picture>),
    All(Vec<Known>),
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Drawing {
    pub name: String,
    pub folder: Option<PathBuf>,
}

#[derive(Debug)]
enum Ask {
    Program(String),
    Drawing(Drawing),
    All,
}

#[derive(Debug)]
pub struct Faces {
    known: HashMap<String, Known>,
    drawings: HashMap<Drawing, Option<Picture>>,
    asks: Sender<Ask>,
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
        told: impl Fn(Found) -> bool + Send + 'static,
    ) -> Self {
        let (asks, asked) = channel();

        thread::spawn(move || look_up(&asked, theme.as_deref(), is_dark, told));

        Self {
            known: HashMap::new(),
            drawings: HashMap::new(),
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
                let _ = self.asks.send(Ask::Program(program.to_owned()));
            }
        }
    }

    pub fn look_for_drawings(&mut self, drawings: impl IntoIterator<Item = Drawing>) {
        for drawing in drawings {
            if !self.drawings.contains_key(&drawing) {
                self.drawings.insert(drawing.clone(), None);
                let _ = self.asks.send(Ask::Drawing(drawing));
            }
        }
    }

    pub fn drawn(&self, drawing: &Drawing) -> Option<Picture> {
        self.drawings.get(drawing)?.clone()
    }

    pub fn learn_a_drawing(&mut self, drawing: Drawing, picture: Option<Picture>) {
        self.drawings.insert(drawing, picture);
    }

    pub fn look_for_all(&self) {
        let _ = self.asks.send(Ask::All);
    }

    pub fn learn(&mut self, program: String, known: Known) {
        self.known.insert(program, known);
    }
}

fn look_up(
    asked: &Receiver<Ask>,
    theme: Option<&str>,
    is_dark: bool,
    told: impl Fn(Found) -> bool,
) {
    const SIDE: u32 = 64;

    let mut shelf = Shelf::default();
    let mut programs: Vec<Entry> = Vec::new();

    for ask in asked {
        let found = match ask {
            Ask::Program(program) => {
                if vde_programs::of_a_window(&programs, &program).is_none() {
                    programs = vde_programs::all();
                }

                let entry = vde_programs::of_a_window(&programs, &program).cloned();
                let icon = entry
                    .as_ref()
                    .and_then(|entry| entry.icon.as_deref())
                    .unwrap_or(&program);
                let picture = shelf.icons(theme, is_dark).drawn(icon, SIDE);

                Found::Program(program, Box::new(Known { entry, picture }))
            }

            Ask::Drawing(drawing) => {
                let picture = shelf.icons(theme, is_dark).drawn_from(
                    drawing.folder.as_deref(),
                    &drawing.name,
                    SIDE,
                );

                Found::Drawing(drawing, picture)
            }

            Ask::All => {
                programs = vde_programs::all();

                let icons = shelf.icons(theme, is_dark);

                Found::All(
                    programs
                        .iter()
                        .map(|entry| Known {
                            picture: entry
                                .icon
                                .as_deref()
                                .and_then(|icon| icons.drawn(icon, SIDE)),
                            entry: Some(entry.clone()),
                        })
                        .collect(),
                )
            }
        };

        if !told(found) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::channel, time::Duration};

    use super::{Faces, Found, Known};

    #[test]
    fn a_program_is_looked_up_once() {
        const PATIENCE: Duration = Duration::from_secs(10);

        let (sender, told) = channel();
        let mut faces = Faces::found_by(None, true, move |found| sender.send(found).is_ok());

        faces.look_for(["no.such.program", "", "no.such.program"]);

        let Found::Program(program, known) = told.recv_timeout(PATIENCE).unwrap() else {
            panic!("one program was asked for");
        };

        assert_eq!(
            (program.as_str(), &*known),
            ("no.such.program", &Known::default())
        );
        faces.learn(program, *known);
        faces.look_for(["no.such.program"]);
        assert!(told.recv_timeout(Duration::from_millis(50)).is_err());
        assert_eq!(faces.id_of("no.such.program"), "no.such.program");
    }
}
