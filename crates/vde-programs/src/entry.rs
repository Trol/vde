use std::collections::HashMap;

use vde_words::Language;

use crate::{folders::said as variable, programs::ENDING, words};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Terminal,
    Browser,
    Files,
    Settings,
    Writing,
    Monitor,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Internet,
    Office,
    Pictures,
    Media,
    Games,
    Building,
    Learning,
    Tools,
    System,
    #[default]
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub about: String,
    pub kind: Kind,
    pub group: Group,
    pub icon: Option<String>,
    pub window: Option<String>,
    pub command: String,
    pub folder: Option<String>,
    pub needs: Option<String>,
    pub is_in_a_terminal: bool,
    pub opens: Vec<String>,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub name: String,
    pub command: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub languages: Vec<String>,
    pub desktops: Vec<String>,
}

impl Person {
    pub fn here() -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(variable)
            .unwrap_or_default();

        let desktops = variable("XDG_CURRENT_DESKTOP").unwrap_or_default();

        Self::of(&locale, &desktops).who_chose(vde_words::chosen())
    }

    fn who_chose(mut self, chosen: Option<Language>) -> Self {
        let Some(chosen) = chosen else {
            return self;
        };

        if chosen == Language::English {
            self.languages.clear();
        } else if self.languages.last().map(String::as_str) != Some(chosen.code()) {
            self.languages
                .splice(..0, [chosen.locale().to_owned(), chosen.code().to_owned()]);
        }

        self
    }

    pub fn of(locale: &str, desktops: &str) -> Self {
        let (whole, variant) = locale.split_once('@').unwrap_or((locale, ""));
        let whole = whole.split('.').next().unwrap_or_default();
        let language = whole.split('_').next().unwrap_or_default();

        let spelled = [
            format!("{whole}@{variant}"),
            whole.to_owned(),
            format!("{language}@{variant}"),
            language.to_owned(),
        ];

        Self {
            languages: spelled
                .into_iter()
                .filter(|spelled| !spelled.is_empty() && !spelled.ends_with('@'))
                .collect(),
            desktops: listed(desktops, ':'),
        }
    }
}

impl Entry {
    pub fn file(&self) -> String {
        format!("{}{ENDING}", self.id)
    }

    pub fn of_a_command(name: String, command: String) -> Self {
        Self {
            id: name.clone(),
            name,
            about: String::new(),
            kind: Kind::Other,
            group: Group::Other,
            icon: None,
            window: None,
            command,
            folder: None,
            needs: None,
            is_in_a_terminal: false,
            opens: Vec::new(),
            actions: Vec::new(),
        }
    }

    pub fn doing(&self, action: &Action) -> Self {
        Self {
            command: action.command.clone(),
            ..self.clone()
        }
    }

    pub fn read(id: &str, text: &str, person: &Person) -> Option<Self> {
        let said = said_in(text);
        let is_so = |key: &str| said.get(key) == Some(&"true");

        if is_so("NoDisplay") || is_so("Hidden") {
            return None;
        }

        Self::told(id, text, person)
    }

    pub fn told(id: &str, text: &str, person: &Person) -> Option<Self> {
        let said = said_in(text);
        let plain = |key: &str| said.get(key).map(|value| unescaped(value));
        let is_so = |key: &str| said.get(key).is_some_and(|value| *value == "true");
        let of_the_person = |key: &str| said_to_the_person(&said, key, person);
        let names_the_desktop = |key: &str| {
            said.get(key).map(|value| {
                listed(value, ';')
                    .iter()
                    .any(|desktop| person.desktops.contains(desktop))
            })
        };

        let is_for_this_desktop = said.get("Type") == Some(&"Application")
            && names_the_desktop("OnlyShowIn") != Some(false)
            && names_the_desktop("NotShowIn") != Some(true);

        if !is_for_this_desktop {
            return None;
        }

        let categories = listed(said.get("Categories").copied().unwrap_or_default(), ';');

        Some(Self {
            id: id.to_owned(),
            name: of_the_person("Name")?,
            about: of_the_person("GenericName")
                .or_else(|| of_the_person("Comment"))
                .unwrap_or_default(),
            kind: Kind::of(&categories),
            group: Group::of(&categories),
            icon: of_the_person("Icon").filter(|icon| !icon.is_empty()),
            window: plain("StartupWMClass"),
            command: plain("Exec")?,
            folder: plain("Path").filter(|folder| !folder.is_empty()),
            needs: plain("TryExec"),
            is_in_a_terminal: is_so("Terminal"),
            opens: listed(said.get("MimeType").copied().unwrap_or_default(), ';'),
            actions: actions_in(
                text,
                said.get("Actions").copied().unwrap_or_default(),
                person,
            ),
        })
    }

    pub fn written(&self) -> String {
        let line = |key: &str, value: Option<&str>| {
            value.map_or_else(String::new, |value| format!("{key}={}\n", escaped(value)))
        };

        [
            "[Desktop Entry]\nType=Application\n".to_owned(),
            line("Name", Some(&self.name)),
            line("Icon", self.icon.as_deref()),
            line("Exec", Some(&self.command)),
            line("Path", self.folder.as_deref()),
            line("TryExec", self.needs.as_deref()),
            line("Terminal", self.is_in_a_terminal.then_some("true")),
        ]
        .concat()
    }
}

impl Kind {
    fn of(categories: &[String]) -> Self {
        const KNOWN: [(&str, Kind); 5] = [
            ("TerminalEmulator", Kind::Terminal),
            ("WebBrowser", Kind::Browser),
            ("FileManager", Kind::Files),
            ("TextEditor", Kind::Writing),
            ("Settings", Kind::Settings),
        ];

        let holds = |category: &str| categories.iter().any(|known| known == category);
        let watches_the_machine = holds("Monitor") && holds("System");

        KNOWN
            .into_iter()
            .find(|(category, _)| holds(category))
            .map(|(_, kind)| kind)
            .or(watches_the_machine.then_some(Self::Monitor))
            .unwrap_or(Self::Other)
    }
}

impl Group {
    pub const ALL: [Self; 10] = [
        Self::Internet,
        Self::Office,
        Self::Pictures,
        Self::Media,
        Self::Games,
        Self::Building,
        Self::Learning,
        Self::Tools,
        Self::System,
        Self::Other,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Internet => words::group_internet(),
            Self::Office => words::group_office(),
            Self::Pictures => words::group_pictures(),
            Self::Media => words::group_media(),
            Self::Games => words::group_games(),
            Self::Building => words::group_programming(),
            Self::Learning => words::group_learning(),
            Self::Tools => words::group_tools(),
            Self::System => words::group_system(),
            Self::Other => words::group_other(),
        }
    }

    fn of(categories: &[String]) -> Self {
        const KNOWN: [(&str, Group); 14] = [
            ("Game", Group::Games),
            ("Development", Group::Building),
            ("Office", Group::Office),
            ("Graphics", Group::Pictures),
            ("AudioVideo", Group::Media),
            ("Audio", Group::Media),
            ("Video", Group::Media),
            ("Network", Group::Internet),
            ("Education", Group::Learning),
            ("Science", Group::Learning),
            ("Settings", Group::System),
            ("System", Group::System),
            ("Utility", Group::Tools),
            ("Accessibility", Group::Tools),
        ];

        KNOWN
            .into_iter()
            .find(|(category, _)| categories.iter().any(|known| known == category))
            .map_or(Self::Other, |(_, group)| group)
    }
}

fn actions_in(text: &str, named: &str, person: &Person) -> Vec<Action> {
    listed(named, ';')
        .iter()
        .filter_map(|action| {
            let said = said_under(text, &format!("[Desktop Action {action}]"));

            Some(Action {
                name: said_to_the_person(&said, "Name", person)?,
                command: unescaped(said.get("Exec")?),
            })
        })
        .collect()
}

fn said_to_the_person(said: &HashMap<&str, &str>, key: &str, person: &Person) -> Option<String> {
    let plain = |key: &str| said.get(key).map(|value| unescaped(value));

    person
        .languages
        .iter()
        .find_map(|language| plain(&format!("{key}[{language}]")))
        .or_else(|| plain(key))
}

pub(crate) fn said_in(text: &str) -> HashMap<&str, &str> {
    said_under(text, "[Desktop Entry]")
}

fn said_under<'a>(text: &'a str, heading: &str) -> HashMap<&'a str, &'a str> {
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != heading)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim_end(), value.trim_start()))
        .collect()
}

fn listed(value: &str, by: char) -> Vec<String> {
    value
        .split(by)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn escaped(value: &str) -> String {
    let mut written = String::with_capacity(value.len());

    for letter in value.chars() {
        match letter {
            '\\' => written.push_str("\\\\"),
            '\n' => written.push_str("\\n"),
            '\t' => written.push_str("\\t"),
            '\r' => written.push_str("\\r"),
            letter => written.push(letter),
        }
    }

    written
}

fn unescaped(value: &str) -> String {
    let mut plain = String::with_capacity(value.len());
    let mut letters = value.chars();

    while let Some(letter) = letters.next() {
        if letter != '\\' {
            plain.push(letter);
            continue;
        }

        match letters.next() {
            Some('s') => plain.push(' '),
            Some('n') => plain.push('\n'),
            Some('t') => plain.push('\t'),
            Some('r') => plain.push('\r'),
            Some('\\') | None => plain.push('\\'),

            Some(other) => {
                plain.push('\\');
                plain.push(other);
            }
        }
    }

    plain
}

#[cfg(test)]
mod tests {
    use vde_words::Language;

    use super::{Action, Entry, Group, Kind, Person};

    #[test]
    fn the_language_that_is_chosen_goes_before_that_of_the_system() {
        let languages = |chosen| person("pl_PL.UTF-8").who_chose(chosen).languages;

        assert_eq!(languages(None), ["pl_PL", "pl"]);
        assert_eq!(languages(Some(Language::Polish)), ["pl_PL", "pl"]);
        assert_eq!(
            languages(Some(Language::German)),
            ["de_DE", "de", "pl_PL", "pl"]
        );
        assert!(languages(Some(Language::English)).is_empty());
    }

    const EDITOR: &str = "
[Desktop Entry]
Type=Application
Name=Editor
Name[it]=Redattore
Name[pt_BR]=Editor de Texto
GenericName=Text Editor
Comment=Writes text
Exec=editor %F
Icon=accessories-editor
Categories=Utility;TextEditor;
Path=/srv
MimeType=text/plain;
Actions=new;silent;unnamed;missing;

[Desktop Action new]
Name=New Window
Name[it]=Nuova finestra
Exec=editor --new

[Desktop Action silent]
Name=Without Command

[Desktop Action unnamed]
Exec=editor --unnamed

[Desktop Action unlisted]
Name=Unlisted
Exec=editor --unlisted
";

    fn person(locale: &str) -> Person {
        Person::of(locale, "VDE")
    }

    fn with(line: &str) -> Option<Entry> {
        Entry::read(
            "editor",
            &EDITOR.replace("Path=/srv", line),
            &person("en_GB.UTF-8"),
        )
    }

    #[test]
    fn what_is_written_is_read_as_the_same() {
        let entry = Entry {
            icon: Some("chat".to_owned()),
            folder: Some("/srv".to_owned()),
            is_in_a_terminal: true,
            ..Entry::of_a_command("Chat".to_owned(), r#"chat "a\\b" %U"#.to_owned())
        };

        assert_eq!(
            Entry::read("Chat", &entry.written(), &person("en_GB")),
            Some(entry)
        );
    }

    #[test]
    fn a_program_is_read_with_what_else_it_can_do() {
        let entry = Entry::read("editor", EDITOR, &person("en_GB.UTF-8")).unwrap();

        assert_eq!(
            entry,
            Entry {
                id: "editor".to_owned(),
                name: "Editor".to_owned(),
                about: "Text Editor".to_owned(),
                kind: Kind::Writing,
                group: Group::Tools,
                icon: Some("accessories-editor".to_owned()),
                window: None,
                command: "editor %F".to_owned(),
                folder: Some("/srv".to_owned()),
                needs: None,
                is_in_a_terminal: false,
                opens: vec!["text/plain".to_owned()],
                actions: vec![Action {
                    name: "New Window".to_owned(),
                    command: "editor --new".to_owned(),
                }],
            }
        );
    }

    #[test]
    fn what_else_a_program_can_do_is_started_as_the_program_itself_is() {
        let entry = Entry::read("editor", EDITOR, &person("it_IT")).unwrap();
        let [action] = entry.actions.as_slice() else {
            panic!("one action has a name and a command: {:?}", entry.actions);
        };

        let done = entry.doing(action);

        assert_eq!(action.name, "Nuova finestra");
        assert_eq!(
            done,
            Entry {
                command: "editor --new".to_owned(),
                ..entry.clone()
            }
        );
    }

    #[test]
    fn a_program_is_named_in_the_language_of_the_person() {
        let named = |locale: &str| Entry::read("editor", EDITOR, &person(locale)).unwrap().name;

        assert_eq!(named("it_IT.UTF-8"), "Redattore");
        assert_eq!(named("pt_BR.UTF-8@latin"), "Editor de Texto");
        assert_eq!(named("pt_PT"), "Editor");
        assert_eq!(named("C"), "Editor");
        assert_eq!(named(""), "Editor");
    }

    #[test]
    fn what_is_hidden_or_of_another_desktop_is_not_shown() {
        for hidden in [
            "Hidden=true",
            "NoDisplay=true",
            "OnlyShowIn=KDE;GNOME;",
            "NotShowIn=GNOME;VDE;",
        ] {
            assert_eq!(with(hidden), None, "{hidden}");
        }

        for shown in ["Hidden=false", "OnlyShowIn=KDE;VDE;", "NotShowIn=KDE;"] {
            assert!(with(shown).is_some(), "{shown}");
        }
    }

    #[test]
    fn what_is_no_program_is_passed_over() {
        let reader = person("C");

        for text in [
            "",
            "[Desktop Entry]",
            "[Desktop Entry]\nType=Link\nName=A\nExec=a",
            "[Desktop Entry]\nType=Application\nName=A",
            "[Desktop Entry]\nType=Application\nExec=a",
        ] {
            assert_eq!(Entry::read("a", text, &reader), None, "{text}");
        }
    }
}
