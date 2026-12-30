use std::{rc::Rc, thread};

use vde_core::Picture;
use vde_status::{Emblem, Emblems, MenuLine, OfEmblems};
use vde_toolkit::{
    Docked, Menus, Sign, Small, Tone,
    widgets::{Entry, Icon},
};

use crate::{Message, faces::Drawing, missed::picture_of, words};

#[derive(Clone, Debug)]
pub enum Asked {
    Press(String),
    Turn(String, i32),
    Choose(String, i32),
    GoBelow(String, Vec<MenuLine>),
}

pub struct Arrow<'a> {
    pub put_away: &'a [String],
    pub is_unfolded: bool,
    pub is_upright: bool,
}

pub struct Shelf {
    source: Option<Emblems>,
    all: Vec<(Emblem, Option<Picture>)>,
}

impl Arrow<'_> {
    fn sign(&self) -> Docked<Message> {
        let icon = match (self.is_upright, self.is_unfolded) {
            (false, false) => Icon::Left,
            (false, true) => Icon::Right,
            (true, false) => Icon::Up,
            (true, true) => Icon::Down,
        };
        let told = if self.is_unfolded {
            words::put_away_again()
        } else {
            words::show_what_is_put_away()
        };

        Docked::Small(Box::new(Small {
            key: "arrow".to_owned(),
            sign: Sign {
                tone: Tone::Faint,
                means: Some(Message::Unfold(!self.is_unfolded)),
                ..Sign::of(icon)
            },
            told: told.to_owned(),
            leaf: None,
        }))
    }
}

impl Shelf {
    pub const fn of(source: Option<Emblems>) -> Self {
        Self {
            all: Vec::new(),
            source,
        }
    }

    pub fn look(&mut self) {
        let known = self.source.as_ref().map(Emblems::all).unwrap_or_default();

        self.learn(known);
    }

    pub fn learn(&mut self, all: Vec<Emblem>) {
        let mut before = std::mem::take(&mut self.all);

        self.all = all
            .into_iter()
            .map(|emblem| {
                let known = before
                    .iter_mut()
                    .find(|(known, _)| known.key == emblem.key && known.image == emblem.image)
                    .and_then(|(_, picture)| picture.take());
                let picture = known.or_else(|| emblem.image.clone().and_then(picture_of));

                (emblem, picture)
            })
            .collect();
    }

    pub fn drawings(&self) -> impl Iterator<Item = Drawing> {
        self.all.iter().filter_map(|(emblem, _)| drawing_of(emblem))
    }

    pub fn take(&self, asked: Asked) -> Option<Vec<Vec<Entry<Message>>>> {
        let source = self.source.as_ref()?;

        match asked {
            Asked::Press(key) => {
                let source = source.clone();

                thread::spawn(move || source.press(key, token()));
            }

            Asked::Turn(key, down) => source.turn(key, down),
            Asked::Choose(key, line) => {
                let source = source.clone();

                thread::spawn(move || source.choose(key, line, token()));
            }

            Asked::GoBelow(key, lines) => return Some(entries(&key, &lines)),
        }

        None
    }

    pub fn menu_of(&self, key: &str, put_away: &[String]) -> Vec<Vec<Entry<Message>>> {
        self.all
            .iter()
            .find(|(emblem, _)| emblem.key == key)
            .map(|(emblem, _)| {
                let is_put_away = put_away.contains(&emblem.id);

                with_a_way_behind_the_arrow(entries(key, &emblem.menu), &emblem.id, is_put_away)
            })
            .unwrap_or_default()
    }

    pub fn signs(
        &self,
        arrow: &Arrow<'_>,
        drawn: impl Fn(&Drawing) -> Option<Picture>,
    ) -> Vec<Docked<Message>> {
        let is_put_away = |emblem: &Emblem| arrow.put_away.contains(&emblem.id);
        let there = || self.all.iter().filter(|(emblem, _)| !emblem.is_hidden);
        let sign = |(emblem, picture): &(Emblem, Option<Picture>)| {
            let picture = drawing_of(emblem)
                .and_then(|drawing| drawn(&drawing))
                .or_else(|| picture.clone());

            self.sign_of(emblem, is_put_away(emblem), picture)
        };

        let behind = there().filter(|(emblem, _)| is_put_away(emblem));
        let kept = there().filter(|(emblem, _)| !is_put_away(emblem));
        let has_some = behind.clone().next().is_some();

        has_some
            .then(|| arrow.sign())
            .into_iter()
            .chain(
                behind
                    .filter(|(emblem, _)| arrow.is_unfolded || emblem.asks_to_be_seen)
                    .map(sign),
            )
            .chain(kept.map(sign))
            .collect()
    }

    fn sign_of(
        &self,
        emblem: &Emblem,
        is_put_away: bool,
        picture: Option<Picture>,
    ) -> Docked<Message> {
        let (key, lines, source) = (emblem.key.clone(), emblem.menu.clone(), self.source.clone());
        let id = emblem.id.clone();

        let menu: Menus<Message> = Rc::new(move || {
            if let Some(source) = &source {
                source.look_at_the_menu(key.clone());
            }

            with_a_way_behind_the_arrow(entries(&key, &lines), &id, is_put_away)
        });
        let turned = emblem.key.clone();

        let sign = Sign {
            picture,
            tone: if emblem.asks_to_be_seen {
                Tone::Warning
            } else {
                Tone::Plain
            },
            means: (!emblem.is_a_menu).then(|| Message::Emblem(Asked::Press(emblem.key.clone()))),
            menu: Some(menu),
            wheeled: Some(Rc::new(move |down| {
                Message::Emblem(Asked::Turn(turned.clone(), down))
            })),
            ..Sign::of(Icon::Window)
        };

        Docked::Small(Box::new(Small {
            key: emblem.key.clone(),
            sign,
            told: emblem.name.clone(),
            leaf: None,
        }))
    }
}

impl From<OfEmblems> for Message {
    fn from(of: OfEmblems) -> Self {
        Self::Emblems(of)
    }
}

fn token() -> Option<String> {
    vde_toolkit::said_to_a_new_program()
        .into_iter()
        .find(|(name, _)| *name == "XDG_ACTIVATION_TOKEN")
        .map(|(_, token)| token)
}

fn drawing_of(emblem: &Emblem) -> Option<Drawing> {
    Some(Drawing {
        name: emblem.icon.clone()?,
        folder: emblem.icons_at.clone(),
    })
}

fn entries(key: &str, lines: &[MenuLine]) -> Vec<Vec<Entry<Message>>> {
    lines
        .split(|line| line.is_a_parting)
        .map(|group| group.iter().map(|line| entry_of(key, line)).collect())
        .filter(|group: &Vec<Entry<Message>>| !group.is_empty())
        .collect()
}

fn with_a_way_behind_the_arrow(
    mut menu: Vec<Vec<Entry<Message>>>,
    id: &str,
    is_put_away: bool,
) -> Vec<Vec<Entry<Message>>> {
    if id.is_empty() {
        return menu;
    }

    let (icon, text) = if is_put_away {
        (Icon::Eye, words::always_show_on_panel())
    } else {
        (Icon::EyeShut, words::put_behind_the_arrow())
    };

    menu.push(vec![Entry {
        means: Message::PutAway(id.to_owned(), !is_put_away),
        icon,
        text: text.to_owned(),
        about: String::new(),
        chords: Vec::new(),
        marked: None,
    }]);
    menu
}

fn entry_of(key: &str, line: &MenuLine) -> Entry<Message> {
    let (text, about) = if line.can_be_chosen {
        (line.text.clone(), String::new())
    } else {
        (String::new(), line.text.clone())
    };
    let has_more = !line.below.is_empty();

    Entry {
        means: Message::Emblem(if has_more {
            Asked::GoBelow(key.to_owned(), line.below.clone())
        } else {
            Asked::Choose(key.to_owned(), line.id)
        }),
        icon: match line.is_on {
            Some(true) => Icon::Check,
            _ if has_more => Icon::Right,
            _ => Icon::Blank,
        },
        text,
        about,
        chords: Vec::new(),
        marked: None,
    }
}

#[cfg(test)]
mod tests {
    use vde_status::{Emblem, MenuLine};
    use vde_toolkit::{Docked, widgets::Icon};

    use super::{Arrow, Asked, Shelf, entries};
    use crate::Message;

    #[test]
    fn what_is_put_away_is_behind_the_arrow_unless_it_asks_to_be_seen() {
        let emblem = |id: &str| Emblem {
            key: id.to_owned(),
            id: id.to_owned(),
            ..Emblem::default()
        };
        let shown = |all: Vec<Emblem>, is_unfolded| {
            let mut shelf = Shelf::of(None);

            shelf.learn(all);

            let arrow = Arrow {
                put_away: &["mail".to_owned()],
                is_unfolded,
                is_upright: false,
            };

            shelf
                .signs(&arrow, |_| None)
                .into_iter()
                .map(|docked| match docked {
                    Docked::Small(small) => small.key,
                    _ => String::new(),
                })
                .collect::<Vec<_>>()
        };
        let asking = Emblem {
            asks_to_be_seen: true,
            ..emblem("mail")
        };

        assert_eq!(shown(vec![emblem("chat")], false), ["chat"]);
        assert_eq!(
            shown(vec![emblem("chat"), emblem("mail")], false),
            ["arrow", "chat"]
        );
        assert_eq!(
            shown(vec![emblem("chat"), emblem("mail")], true),
            ["arrow", "mail", "chat"]
        );
        assert_eq!(
            shown(vec![emblem("chat"), asking], false),
            ["arrow", "mail", "chat"]
        );
    }

    #[test]
    fn a_menu_of_a_program_is_parted_marked_and_goes_on_below() {
        let line = |id: i32, text: &str| MenuLine {
            id,
            text: text.to_owned(),
            can_be_chosen: true,
            ..MenuLine::default()
        };
        let lines = [
            MenuLine {
                can_be_chosen: false,
                ..line(1, "Joined")
            },
            MenuLine {
                is_a_parting: true,
                ..line(2, "")
            },
            MenuLine {
                is_on: Some(true),
                ..line(3, "Stay quiet")
            },
            MenuLine {
                below: vec![line(5, "Italy")],
                ..line(4, "Exit nodes")
            },
        ];
        let menu = entries("mail", &lines);
        let shown: Vec<Vec<(Icon, &str, &str)>> = menu
            .iter()
            .map(|group| {
                group
                    .iter()
                    .map(|entry| (entry.icon, entry.text.as_str(), entry.about.as_str()))
                    .collect()
            })
            .collect();

        assert_eq!(
            shown,
            [
                vec![(Icon::Blank, "", "Joined")],
                vec![
                    (Icon::Check, "Stay quiet", ""),
                    (Icon::Right, "Exit nodes", "")
                ]
            ]
        );
        assert!(matches!(
            &menu[1][0].means,
            Message::Emblem(Asked::Choose(key, 3)) if key == "mail"
        ));
        assert!(matches!(
            &menu[1][1].means,
            Message::Emblem(Asked::GoBelow(_, below)) if below[0].id == 5
        ));
    }
}
