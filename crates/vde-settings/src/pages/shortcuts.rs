use std::rc::Rc;

use vde_config::{AskedFor, Bindings, Does, Fixed, Numbered, Settings, SuperAlone, Taken};
use vde_core::{Chord, Holding};
use vde_programs::Entry;
use vde_toolkit::{
    Drops, Element, Setting, Tone,
    widgets::{self, Icon, Question},
};

use crate::{
    Message, SettingsApp,
    sheet::{Change, Row, Sheet},
};

pub const PROGRAM: &str = "program for a key";

const GROUPS: [&str; 5] = [
    "Windows",
    "Desktops",
    "Programs of the desktop",
    "Pictures of the screen",
    "Sound, brightness and music",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    Does(Does),
    Begins {
        command: String,
        before: Option<Chord>,
    },
    AskedFor {
        program: String,
        id: String,
        asked: AskedFor,
    },
}

#[derive(Debug, Default)]
pub struct Shortcuts {
    pub programs: Vec<Entry>,
    adding: Vec<String>,
}

#[derive(Debug)]
pub enum Struck {
    Needed,
    Always(Fixed),
    Taken(Box<Question<Message>>),
    Free,
}

impl Wanted {
    fn is_there(&self, keys: &Bindings, chord: Chord) -> bool {
        match self {
            Self::Does(does) => keys.of(*does).contains(&chord),
            Self::Begins { before, .. } => *before == Some(chord),
            Self::AskedFor { asked, .. } => asked.keys == Some(chord),
        }
    }

    pub fn change(&self, chord: Option<Chord>) -> Change {
        let wanted = self.clone();

        Change::by(move |settings| {
            let keys = &mut settings.keys;

            match &wanted {
                Self::Does(does) => keys.change(*does, chord.into_iter().collect()),

                Self::Begins { command, before } => {
                    if let Some(before) = before {
                        keys.programs.remove(before);
                    }

                    if let Some(chord) = chord {
                        keys.begin(command.clone(), chord);
                    }
                }

                Self::AskedFor { program, id, asked } => keys.ask(
                    program,
                    id,
                    AskedFor {
                        about: asked.about.clone(),
                        keys: chord,
                    },
                ),
            }
        })
    }
}

impl Shortcuts {
    pub fn add(&mut self, command: String) {
        if !command.trim().is_empty() && !self.adding.contains(&command) {
            self.adding.push(command);
        }
    }

    pub fn was_given(&mut self, wanted: &Wanted) {
        if let Wanted::Begins {
            command,
            before: None,
        } = wanted
        {
            self.adding.retain(|adding| adding != command);
        }
    }

    pub fn struck(&self, wanted: Wanted, chord: Option<Chord>, keys: &Bindings) -> Struck {
        let Some(chord) = chord else {
            return Struck::Free;
        };

        if chord.is_needed_to_type() {
            return Struck::Needed;
        }

        if wanted.is_there(keys, chord) {
            return Struck::Free;
        }

        match keys.taken(chord) {
            None => Struck::Free,
            Some(Taken::Always(fixed)) => Struck::Always(fixed),

            Some(taken) => {
                let question = Question::new(
                    format!("{} is taken", chord.told()),
                    format!(
                        "It is used for “{}”. Use it here instead?",
                        self.told(&taken)
                    ),
                    "Use it here",
                    Message::Bind(wanted, Some(chord)),
                );

                Struck::Taken(Box::new(question.or("Leave it")))
            }
        }
    }

    fn told(&self, taken: &Taken) -> String {
        match taken {
            Taken::Always(fixed) => told_of_the_fixed(*fixed).0.to_owned(),

            Taken::Does(does) if [GROUPS[0], GROUPS[1]].contains(&told(*does).0) => {
                format!("{}: {}", told(*does).0, told(*does).1)
            }

            Taken::Does(does) => told(*does).1.to_owned(),
            Taken::Begins(command) => self.name_of(command),

            Taken::AskedForBy { program, about } => {
                format!("{}: {about}", self.name_of_a_window(program))
            }

            Taken::Numbered(numbered, number) => {
                format!("{}, number {number}", told_of_numbers(*numbered))
            }
        }
    }

    pub fn program_of(&self, asked: &Message) -> Option<&Entry> {
        match asked {
            Message::AddAKeyFor(command) => self.program_begun_by(command),
            _ => None,
        }
    }

    pub fn program_called(&self, name: &str) -> Option<&Entry> {
        self.programs
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
            .or_else(|| vde_programs::of_a_window(&self.programs, name))
    }

    fn program_begun_by(&self, command: &str) -> Option<&Entry> {
        let id = id_of(command);

        self.programs.iter().find(|entry| entry.id == id)
    }

    fn name_of(&self, command: &str) -> String {
        self.program_begun_by(command)
            .map_or_else(|| id_of(command).to_owned(), |entry| entry.name.clone())
    }

    fn name_of_a_window(&self, program: &str) -> String {
        match vde_programs::of_a_window(&self.programs, program) {
            Some(entry) => entry.name.clone(),
            None if program.is_empty() => "Programs without a name".to_owned(),
            None => program.to_owned(),
        }
    }

    pub fn options(&self, typed: &str) -> Vec<(String, Message)> {
        let typed = typed.trim();
        let own = (!typed.is_empty()).then(|| {
            (
                format!("Run the command {typed}"),
                Message::AddAKeyFor(typed.to_owned()),
            )
        });

        self.programs
            .iter()
            .map(|entry| (entry.name.clone(), Message::AddAKeyFor(entry.file())))
            .chain(own)
            .collect()
    }
}

fn id_of(command: &str) -> &str {
    command.strip_suffix(".desktop").unwrap_or(command)
}

pub fn why_needed() -> &'static str {
    "That key is needed to write. Hold Ctrl, Alt or Super with it."
}

pub fn why_always(fixed: Fixed) -> String {
    let (does, _) = told_of_the_fixed(fixed);

    format!("That key always does the same: {}.", does.to_lowercase())
}

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    let keys = sheet.now(|settings| &mut settings.keys);

    sheet.group("Your own", own(&keys, app));

    for (program, asked) in &keys.asked {
        let rows = asked
            .iter()
            .map(|(id, asked)| asked_for(program, id, asked, app))
            .collect();

        sheet.group(app.shortcuts.name_of_a_window(program), rows);
    }

    for group in GROUPS {
        let mut rows: Vec<Row> = Vec::new();

        if group == GROUPS[1] {
            rows.extend(
                Numbered::ALL
                    .into_iter()
                    .filter(|numbered| *numbered != Numbered::Button)
                    .map(|numbered| with_a_number(&keys, numbered)),
            );
        }

        if group == GROUPS[2] {
            const ALONE: [(&str, SuperAlone); 3] = [
                ("Start menu", SuperAlone::Menu),
                ("All windows", SuperAlone::AllWindows),
                ("Nothing", SuperAlone::Nothing),
            ];

            rows.push(sheet.choice("Super alone opens", "", &ALONE, |settings| {
                &mut settings.keys.super_alone
            }));
            rows.push(with_a_number(&keys, Numbered::Button));
        }

        rows.extend(
            Does::ALL
                .into_iter()
                .filter(|does| told(*does).0 == group)
                .map(|does| row_of(sheet, &keys, does)),
        );
        sheet.group(group, rows);
    }

    let fixed = Fixed::ALL
        .into_iter()
        .map(|fixed| {
            let (does, by) = told_of_the_fixed(fixed);

            Row::of(
                does,
                by,
                Element::row(vec![
                    Element::text(does),
                    Element::Spread,
                    Element::toned(by, Tone::Faint),
                ]),
            )
        })
        .collect();

    sheet.group("Always the same", fixed);
}

pub fn row_of(sheet: &mut Sheet, keys: &Bindings, does: Does) -> Row {
    let undo = keys
        .unless_usual(does)
        .map(|_| back_to_the_usual(does).into());

    sheet.chords(told(does).1, keys.of(does), undo, move |chord| {
        Message::Strike(Wanted::Does(does), chord)
    })
}

fn back_to_the_usual(does: Does) -> Change {
    Change::by(move |settings| settings.keys.change(does, does.usual()))
}

fn own(keys: &Bindings, app: &SettingsApp) -> Vec<Row> {
    let SettingsApp {
        shortcuts, faces, ..
    } = app;

    let row = |command: &str, before: Option<Chord>| {
        let name = shortcuts.name_of(command);
        let about = if before.is_some() {
            ""
        } else {
            "Click here and press the keys for it"
        };
        let wanted = Wanted::Begins {
            command: command.to_owned(),
            before,
        };
        let struck = wanted.clone();
        let chords = Setting::Chords {
            chords: before.into_iter().collect(),
            struck: Rc::new(move |chord| Message::Strike(struck.clone(), chord)),
        };

        Row::of(
            &name,
            command,
            faces.beside(
                shortcuts.program_begun_by(command),
                Element::row(vec![
                    Element::setting(name.clone(), about, chords, None),
                    Element::icon(Icon::Trash, Some(Message::Bind(wanted, None)))
                        .told("Take it away"),
                ]),
            ),
        )
    };
    let add = Row::of(
        "Add a shortcut",
        "program command",
        Element::setting(
            "Add a shortcut",
            "For a program, or any command you type",
            Setting::Drops {
                text: "Choose".to_owned(),
                drops: Drops::Leaf(PROGRAM),
            },
            None,
        ),
    );

    keys.programs
        .iter()
        .map(|(chord, command)| row(command, Some(*chord)))
        .chain(shortcuts.adding.iter().map(|command| row(command, None)))
        .chain([add])
        .collect()
}

fn asked_for(program: &str, id: &str, asked: &AskedFor, app: &SettingsApp) -> Row {
    let entry = vde_programs::of_a_window(&app.shortcuts.programs, program);
    let wanted = Wanted::AskedFor {
        program: program.to_owned(),
        id: id.to_owned(),
        asked: asked.clone(),
    };
    let chords = Setting::Chords {
        chords: asked.keys.into_iter().collect(),
        struck: Rc::new(move |chord| Message::Strike(wanted.clone(), chord)),
    };
    let (program, id) = (program.to_owned(), id.to_owned());

    let forget = Change::by(move |settings| settings.keys.forget(&program, &id));

    Row::of(
        &asked.about,
        "",
        app.faces.beside(
            entry,
            Element::row(vec![
                Element::setting(asked.about.clone(), "", chords, None),
                Element::icon(Icon::Trash, Some(forget.into()))
                    .told("Forget it, so that it asks again"),
            ]),
        ),
    )
}

fn with_a_number(keys: &Bindings, numbered: Numbered) -> Row {
    const HELD: [&str; 9] = [
        "super",
        "ctrl+super",
        "alt+super",
        "shift+super",
        "ctrl+shift+super",
        "ctrl+alt",
        "alt",
        "ctrl",
        "",
    ];

    let shown = |held: Holding| {
        if held.0.is_empty() {
            "None".to_owned()
        } else {
            format!("{} + 1 … 9", held.told())
        }
    };
    let now = keys.numbers.of(numbered);
    let changed = move |held: Holding| {
        Change::by(move |settings: &mut Settings| settings.keys.numbers.change(numbered, held))
    };

    let menu = Rc::new(move || {
        let entries = HELD
            .into_iter()
            .filter_map(|held| Holding::try_from(held.to_owned()).ok())
            .map(|held| widgets::Entry {
                means: changed(held).into(),
                icon: if held == now {
                    Icon::Check
                } else {
                    Icon::Blank
                },
                text: shown(held),
                about: String::new(),
                chords: Vec::new(),
                marked: None,
            })
            .collect();

        vec![entries]
    });
    let usual = Bindings::default().numbers.of(numbered);
    let undo = (now != usual).then(|| changed(usual).into());
    let name = told_of_numbers(numbered);
    let control = Setting::Drops {
        text: shown(now),
        drops: Drops::Menu(menu),
    };

    Row::of(name, "number", Element::setting(name, "", control, undo))
}

const fn told_of_numbers(numbered: Numbered) -> &'static str {
    match numbered {
        Numbered::Button => "Press a button of the panel",
        Numbered::Desktop => "Straight to a desktop",
        Numbered::TakeToTheDesktop => "Straight to a desktop, with the window",
    }
}

const fn told_of_the_fixed(fixed: Fixed) -> (&'static str, &'static str) {
    match fixed {
        Fixed::HearsTheKeysAgain => (
            "Take the keys back from a program that has them all",
            "Super + Escape",
        ),
        Fixed::GoesToAConsole => ("To a text console", "Ctrl + Alt + F1 … F12"),
        Fixed::Leaves => ("End the session", "Ctrl + Alt + Backspace"),
    }
}

const fn told(does: Does) -> (&'static str, &'static str) {
    let [windows, desktops, programs, pictures, media] = GROUPS;

    match does {
        Does::SwitchWindows => (windows, "Switch to another"),
        Does::SwitchWindowsBack => (windows, "Switch to another, backwards"),
        Does::Close => (windows, "Close"),
        Does::Minimize => (windows, "Minimize"),
        Does::Maximize => (windows, "Maximize, or as it was"),
        Does::FillTheScreen => (windows, "Fill the whole screen, or as it was"),
        Does::StayOnTop => (windows, "Stay on top, or no longer"),
        Does::StepLeft => (windows, "To the left half"),
        Does::StepRight => (windows, "To the right half"),
        Does::StepUp => (windows, "Larger, or to the upper quarter"),
        Does::StepDown => (windows, "Smaller, or to the lower quarter"),
        Does::SendLeft => (windows, "To the screen on the left"),
        Does::SendRight => (windows, "To the screen on the right"),
        Does::SendUp => (windows, "To the screen above"),
        Does::SendDown => (windows, "To the screen below"),
        Does::DesktopBefore => (desktops, "The one before"),
        Does::DesktopAfter => (desktops, "The next one"),
        Does::TakeToTheDesktopBefore => (desktops, "The one before, with the window"),
        Does::TakeToTheDesktopAfter => (desktops, "The next one, with the window"),
        Does::ShowAllWindows => (desktops, "Show all windows at once, or not"),
        Does::ShowTheDesktop => (desktops, "Put all windows away, or back"),
        Does::Search => (programs, "Search"),
        Does::Clipboard => (programs, "Clipboard"),
        Does::Lock => (programs, "Lock"),
        Does::Files => (programs, "Files"),
        Does::Settings => (programs, "Settings"),
        Does::Terminal => (programs, "Terminal"),
        Does::Picture => (pictures, "Of what you choose"),
        Does::PictureOfTheScreen => (pictures, "Of the whole screen"),
        Does::PictureOfTheWindow => (pictures, "Of the window"),
        Does::Louder => (media, "Louder"),
        Does::Quieter => (media, "Quieter"),
        Does::Silent => (media, "Sound off, or on"),
        Does::Microphone => (media, "Microphone off, or on"),
        Does::Brighter => (media, "Brighter"),
        Does::Darker => (media, "Darker"),
        Does::PlayOrPause => (media, "Play or pause"),
        Does::Stop => (media, "Stop"),
        Does::Next => (media, "Next"),
        Does::Previous => (media, "Previous"),
    }
}

#[cfg(test)]
mod tests {
    use vde_config::{Does, Settings};

    use super::{Shortcuts, Struck, Wanted};

    #[test]
    fn a_key_is_given_asked_about_or_refused() {
        let mut settings = Settings::default();
        let mut shortcuts = Shortcuts::default();
        let wanted = Wanted::Begins {
            command: "org.kde.kate.desktop".to_owned(),
            before: None,
        };

        shortcuts.add("org.kde.kate.desktop".to_owned());

        let struck = |settings: &Settings, chord: &str| {
            shortcuts.struck(wanted.clone(), chord.parse().ok(), &settings.keys)
        };

        assert!(matches!(struck(&settings, "k"), Struck::Needed));
        assert!(matches!(struck(&settings, "super+l"), Struck::Taken(_)));
        assert!(matches!(struck(&settings, "super+2"), Struck::Taken(_)));
        assert!(matches!(
            struck(&settings, "ctrl+alt+backspace"),
            Struck::Always(_)
        ));

        assert!(matches!(struck(&settings, "super+k"), Struck::Free));

        wanted.change("super+k".parse().ok()).make(&mut settings);

        assert_eq!(settings.keys.programs.len(), 1);

        let moved = Wanted::Begins {
            command: "org.kde.kate.desktop".to_owned(),
            before: "super+k".parse().ok(),
        };

        moved.change("super+l".parse().ok()).make(&mut settings);

        assert_eq!(settings.keys.programs.len(), 1);
        assert!(settings.keys.of(Does::Lock).is_empty());

        shortcuts.was_given(&wanted);

        assert!(shortcuts.adding.is_empty());
    }
}
