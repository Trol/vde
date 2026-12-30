use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Terminal,
    Browser,
    Files,
    Settings,
    Writing,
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
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub languages: Vec<String>,
    pub desktops: Vec<String>,
}

impl Person {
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
        }
    }

    pub fn read(id: &str, text: &str, person: &Person) -> Option<Self> {
        let said = said_in(text);
        let plain = |key: &str| said.get(key).map(|value| unescaped(value));
        let is_so = |key: &str| said.get(key).is_some_and(|value| *value == "true");
        let of_the_person = |key: &str| {
            person
                .languages
                .iter()
                .find_map(|language| plain(&format!("{key}[{language}]")))
                .or_else(|| plain(key))
        };
        let names_the_desktop = |key: &str| {
            said.get(key).map(|value| {
                listed(value, ';')
                    .iter()
                    .any(|desktop| person.desktops.contains(desktop))
            })
        };

        let is_shown = said.get("Type") == Some(&"Application")
            && !is_so("NoDisplay")
            && !is_so("Hidden")
            && names_the_desktop("OnlyShowIn") != Some(false)
            && names_the_desktop("NotShowIn") != Some(true);

        if !is_shown {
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
        })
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

        KNOWN
            .into_iter()
            .find(|(category, _)| categories.iter().any(|known| known == category))
            .map_or(Self::Other, |(_, kind)| kind)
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

    pub const fn name(self) -> &'static str {
        match self {
            Self::Internet => "Internet",
            Self::Office => "Office",
            Self::Pictures => "Pictures",
            Self::Media => "Sound and video",
            Self::Games => "Games",
            Self::Building => "Programming",
            Self::Learning => "Learning",
            Self::Tools => "Tools",
            Self::System => "System",
            Self::Other => "Other",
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

fn said_in(text: &str) -> HashMap<&str, &str> {
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != "[Desktop Entry]")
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
    use super::{Entry, Group, Kind, Person};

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

[Desktop Action new]
Name=New Window
Exec=editor --new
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
    fn a_program_is_read_without_what_else_it_can_do() {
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
