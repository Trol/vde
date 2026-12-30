use std::{fmt, rc::Rc, sync::Arc};

use vde_config::Settings;
use vde_core::Chord;
use vde_toolkit::{
    Drops, Element, Setting, Text, Tone, Typing,
    widgets::{Entry, Icon, Number},
};

use crate::Message;

pub trait Lens<T>:
    for<'a> Fn(&'a mut Settings) -> &'a mut T + Clone + Send + Sync + 'static
{
}

impl<T, L> Lens<T> for L where
    L: for<'a> Fn(&'a mut Settings) -> &'a mut T + Clone + Send + Sync + 'static
{
}

pub trait Kept: Clone + PartialEq + Send + Sync + 'static {}

impl<T: Clone + PartialEq + Send + Sync + 'static> Kept for T {}

#[derive(Clone)]
pub struct Change(Arc<dyn Fn(&mut Settings) + Send + Sync>);

#[derive(Clone, Copy, Debug)]
pub struct Reach<T> {
    pub least: T,
    pub most: T,
    pub step: f64,
    pub unit: &'static str,
}

pub struct Row {
    words: String,
    pub element: Element<Message>,
}

pub enum Body {
    Rows(Vec<Row>),
    Free(Box<Element<Message>>),
}

pub struct Group {
    pub name: String,
    pub body: Body,
}

pub struct Sheet {
    now: Settings,
    usual: Settings,
    pub groups: Vec<Group>,
}

impl fmt::Debug for Change {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Change")
    }
}

impl Change {
    pub fn by(change: impl Fn(&mut Settings) + Send + Sync + 'static) -> Self {
        Self(Arc::new(change))
    }

    pub fn to<T: Kept>(lens: impl Lens<T>, value: T) -> Self {
        Self::by(move |settings| *lens(settings) = value.clone())
    }

    pub fn make(&self, settings: &mut Settings) {
        (self.0)(settings);
    }
}

impl From<Change> for Message {
    fn from(change: Change) -> Self {
        Self::Change(change)
    }
}

impl Row {
    pub fn of(name: &str, about: &str, element: Element<Message>) -> Self {
        Self {
            words: format!("{name} {about}").to_lowercase(),
            element,
        }
    }

    pub fn is_about(&self, sought: &[String]) -> bool {
        sought.iter().all(|word| self.words.contains(word))
    }
}

impl Group {
    pub fn view(self) -> Element<Message> {
        const ABOVE_A_NAME: f32 = 4.0;

        let body = match self.body {
            Body::Free(element) => *element,
            Body::Rows(rows) => Element::Rows(rows.into_iter().map(|row| row.element).collect()),
        };

        if self.name.is_empty() {
            body
        } else {
            Element::column(vec![Element::gap(ABOVE_A_NAME), heading(self.name), body])
        }
    }
}

impl Sheet {
    pub fn of(settings: &Settings) -> Self {
        Self {
            now: settings.clone(),
            usual: Settings::default(),
            groups: Vec::new(),
        }
    }

    pub fn group(&mut self, name: impl Into<String>, rows: Vec<Row>) {
        self.groups.push(Group {
            name: name.into(),
            body: Body::Rows(rows),
        });
    }

    pub fn free(&mut self, name: impl Into<String>, element: Element<Message>) {
        self.groups.push(Group {
            name: name.into(),
            body: Body::Free(Box::new(element)),
        });
    }

    pub fn now<T: Kept>(&mut self, lens: impl Lens<T>) -> T {
        lens(&mut self.now).clone()
    }

    fn undo<T: Kept>(&mut self, lens: impl Lens<T>) -> Option<Message> {
        let usual = lens(&mut self.usual).clone();

        (*lens(&mut self.now) != usual).then(|| Change::to(lens, usual).into())
    }

    fn row<T: Kept>(
        &mut self,
        (name, about): (&str, &str),
        control: Setting<Message>,
        lens: impl Lens<T>,
    ) -> Row {
        let undo = self.undo(lens);

        Row::of(name, about, Element::setting(name, about, control, undo))
    }

    pub fn switch(&mut self, name: &str, about: &str, lens: impl Lens<bool>) -> Row {
        let is_on = self.now(lens.clone());
        let turned = Change::to(lens.clone(), !is_on).into();

        self.row((name, about), Setting::Switch { is_on, turned }, lens)
    }

    pub fn choice<T: Kept>(
        &mut self,
        name: &str,
        about: &str,
        options: &[(&str, T)],
        lens: impl Lens<T>,
    ) -> Row {
        let now = self.now(lens.clone());
        let control = Setting::Choice {
            chosen: options.iter().position(|(_, value)| *value == now),
            options: options
                .iter()
                .map(|(name, value)| {
                    let change = Change::to(lens.clone(), value.clone());

                    ((*name).to_owned(), change.into())
                })
                .collect(),
        };

        self.row((name, about), control, lens)
    }

    pub fn drops<T: Kept>(
        &mut self,
        name: &str,
        about: &str,
        options: Vec<(String, T)>,
        lens: impl Lens<T>,
    ) -> Row {
        let now = self.now(lens.clone());
        let text = options
            .iter()
            .find(|(_, value)| *value == now)
            .map(|(name, _)| name.clone())
            .unwrap_or_default();
        let changed = lens.clone();

        let menu = Rc::new(move || {
            let entries = options
                .iter()
                .map(|(name, value)| Entry {
                    means: Change::to(changed.clone(), value.clone()).into(),
                    icon: if *value == now {
                        Icon::Check
                    } else {
                        Icon::Blank
                    },
                    text: name.clone(),
                    about: String::new(),
                    chords: Vec::new(),
                    marked: None,
                })
                .collect();

            vec![entries]
        });
        let control = Setting::Drops {
            text,
            drops: Drops::Menu(menu),
        };

        self.row((name, about), control, lens)
    }

    pub fn leaf<T: Kept>(
        &mut self,
        name: &str,
        about: &str,
        (text, leaf): (String, &'static str),
        lens: impl Lens<T>,
    ) -> Row {
        let control = Setting::Drops {
            text,
            drops: Drops::Leaf(leaf),
        };

        self.row((name, about), control, lens)
    }

    pub fn number(
        &mut self,
        name: &str,
        about: &str,
        reach: Reach<u32>,
        lens: impl Lens<u32>,
    ) -> Row {
        let value = self.now(lens.clone()).clamp(reach.least, reach.most);
        let changed = lens.clone();
        let control = Setting::Slider {
            number: Number {
                value: value.into(),
                least: reach.least.into(),
                most: reach.most.into(),
                step: reach.step,
                unit: reach.unit,
                is_whole: true,
                is_slid: true,
                is_said_at_the_end: false,
            },
            slid: Rc::new(move |value| Change::to(changed.clone(), value.round() as u32).into()),
        };

        self.row((name, about), control, lens)
    }

    pub fn share(
        &mut self,
        name: &str,
        about: &str,
        reach: Reach<f64>,
        lens: impl Lens<f64>,
    ) -> Row {
        let current = self.now(lens.clone());
        let value = if current.is_finite() {
            current
        } else {
            *lens(&mut self.usual)
        }
        .clamp(reach.least, reach.most);
        let changed = lens.clone();
        let control = Setting::Slider {
            number: Number {
                value,
                least: reach.least,
                most: reach.most,
                step: reach.step,
                unit: reach.unit,
                is_whole: false,
                is_slid: true,
                is_said_at_the_end: false,
            },
            slid: Rc::new(move |value| {
                let rounded = (value * 100.0).round() / 100.0;

                Change::to(changed.clone(), rounded).into()
            }),
        };

        self.row((name, about), control, lens)
    }

    pub fn chords(
        &mut self,
        name: &str,
        chords: Vec<Chord>,
        undo: Option<Message>,
        struck: impl Fn(Option<Chord>) -> Message + 'static,
    ) -> Row {
        let control = Setting::Chords {
            chords,
            struck: Rc::new(struck),
        };

        Row::of(name, "", Element::setting(name, "", control, undo))
    }
}

pub fn heading(text: impl Into<String>) -> Element<Message> {
    Element::Text(Text {
        text: text.into(),
        tone: Tone::Faint,
        is_bold: true,
        ..Text::default()
    })
}

pub fn field(
    key: &str,
    text: &str,
    unless_typed: &str,
    typed: impl Fn(String) -> Message + 'static,
) -> Typing<Message> {
    Typing {
        key: key.to_owned(),
        text: text.to_owned(),
        unless_typed: unless_typed.to_owned(),
        icon: None,
        takes_the_keys: false,
        is_wide: true,
        is_secret: false,
        selects: None,
        typed: Rc::new(typed),
        entered: None,
    }
}

pub fn search(
    key: &str,
    text: &str,
    unless_typed: &str,
    typed: impl Fn(String) -> Message + 'static,
) -> Element<Message> {
    Element::Typing(Typing {
        icon: Some(Icon::Search),
        takes_the_keys: true,
        ..field(key, text, unless_typed, typed)
    })
}

#[cfg(test)]
mod tests {
    use vde_config::Settings;

    use super::{Change, Sheet};

    #[test]
    fn a_row_changes_what_it_shows_and_offers_the_usual_once_it_is_another() {
        let mut settings = Settings::default();

        let before = settings.panel.is_stacked;

        assert!(
            Sheet::of(&settings)
                .undo(|settings| &mut settings.panel.is_stacked)
                .is_none()
        );

        Change::to(
            |settings: &mut Settings| &mut settings.panel.is_stacked,
            !before,
        )
        .make(&mut settings);

        assert_eq!(settings.panel.is_stacked, !before);
        assert!(
            Sheet::of(&settings)
                .undo(|settings| &mut settings.panel.is_stacked)
                .is_some()
        );
    }
}
