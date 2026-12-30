use std::rc::Rc;

use vde_programs::{Beginner, Beginners, Entry};
use vde_toolkit::{Desk, Element, Setting, Tone, Typing, widgets::Icon};
use vde_words::common;

use crate::{Message, faces::Faces, sheet::heading, words};

#[derive(Clone, Debug)]
pub enum Asked {
    Turn(String, bool),
    TakeAway(String),
    Look(String),
    Add(Box<Entry>),
}

#[derive(Default)]
pub struct Beginning {
    all: Vec<Beginner>,
    programs: Vec<Entry>,
    sought: String,
    kept: Option<Beginners>,
}

impl Beginning {
    pub fn look(&mut self) {
        self.kept = Beginners::of_the_person();
        self.programs = vde_programs::all();
        self.sought.clear();
        self.read();
    }

    fn read(&mut self) {
        self.all = self.kept.as_ref().map(Beginners::all).unwrap_or_default();
    }

    pub fn take(&mut self, asked: Asked, desk: &mut Desk<Message>) {
        let Some(kept) = &self.kept else {
            return;
        };
        let done = match asked {
            Asked::Turn(id, is_on) => kept.turn(&id, is_on),
            Asked::TakeAway(id) => kept.take_away(&id),

            Asked::Look(sought) => {
                self.sought = sought;
                return;
            }

            Asked::Add(entry) => {
                self.sought.clear();
                kept.add(&entry)
            }
        };

        if let Err(error) = done {
            desk.say(error.to_string());
        }

        self.read();
    }

    pub fn view(&self, faces: &Faces) -> Element<Message> {
        let search = Element::Typing(Typing {
            key: "beginning".to_owned(),
            text: self.sought.clone(),
            unless_typed: words::beginning_add_program().to_owned(),
            icon: Some(Icon::Search),
            takes_the_keys: false,
            is_wide: true,
            selects: None,
            typed: Rc::new(|sought| Message::Beginning(Asked::Look(sought))),
            entered: None,
        });
        let found: Vec<Element<Message>> = self
            .found()
            .map(|entry| {
                let means = Message::Beginning(Asked::Add(Box::new(entry.clone())));

                let row = Element::setting(
                    &entry.name,
                    &entry.about,
                    Setting::Press {
                        text: words::beginning_add().to_owned(),
                        means: Some(means),
                    },
                    None,
                );

                faces.beside(Some(entry), row)
            })
            .collect();
        let mut parts = vec![search];

        if !found.is_empty() {
            parts.push(Element::Rows(found));
        }

        parts.push(heading(words::beginning_starts_by_itself()));
        parts.push(if self.all.is_empty() {
            Element::toned(common::none(), Tone::Faint)
        } else {
            Element::Rows(
                self.all
                    .iter()
                    .map(|one| self.line_of(one, faces))
                    .collect(),
            )
        });
        Element::column(parts)
    }

    fn line_of(&self, Beginner { entry, is_on }: &Beginner, faces: &Faces) -> Element<Message> {
        let turned = Message::Beginning(Asked::Turn(entry.id.clone(), !is_on));
        let switch = Element::setting(
            &entry.name,
            &entry.about,
            Setting::Switch {
                is_on: *is_on,
                turned,
            },
            None,
        );
        let is_ones_own = self
            .kept
            .as_ref()
            .is_some_and(|kept| kept.can_be_taken_away(&entry.id));

        let row = if is_ones_own {
            let means = Message::Beginning(Asked::TakeAway(entry.id.clone()));

            Element::row(vec![
                switch,
                Element::icon(Icon::Trash, Some(means)).told(words::beginning_take_off()),
            ])
        } else {
            switch
        };

        faces.beside(Some(entry), row)
    }

    fn found(&self) -> impl Iterator<Item = &Entry> {
        const MOST: usize = 8;

        let sought = self.sought.trim().to_lowercase();
        let is_sought = !sought.is_empty();

        self.programs
            .iter()
            .filter(move |entry| is_sought && entry.name.to_lowercase().contains(&sought))
            .filter(|entry| {
                self.all
                    .iter()
                    .all(|beginner| beginner.entry.id != entry.id)
            })
            .take(MOST)
    }
}

#[cfg(test)]
mod tests {
    use vde_programs::{Beginner, Entry};

    use super::Beginning;

    #[test]
    fn a_program_is_found_by_its_name_unless_it_begins_already() {
        let program = |name: &str| Entry::of_a_command(name.to_owned(), name.to_owned());
        let mut beginning = Beginning {
            all: vec![Beginner {
                entry: program("Chat"),
                is_on: true,
            }],
            programs: ["Chat", "Chart", "Mail"].map(program).into(),
            ..Beginning::default()
        };
        let found = |beginning: &Beginning| {
            beginning
                .found()
                .map(|entry| entry.name.clone())
                .collect::<Vec<_>>()
        };

        assert!(found(&beginning).is_empty());

        beginning.sought = " cha".to_owned();

        assert_eq!(found(&beginning), ["Chart"]);
    }
}
