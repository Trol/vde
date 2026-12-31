use crate::{
    command::{found, has_a_terminal},
    entry::{Entry, Kind},
};

pub fn task_managers(entries: &[Entry]) -> Vec<Entry> {
    ranked(entries, has_a_terminal(), |program| {
        found(program).is_some()
    })
}

pub fn task_manager<'a>(managers: &'a [Entry], chosen: Option<&str>) -> Option<&'a Entry> {
    chosen
        .and_then(|id| managers.iter().find(|manager| manager.id == id))
        .or_else(|| managers.first())
}

fn ranked(
    entries: &[Entry],
    has_a_terminal: bool,
    is_installed: impl Fn(&str) -> bool,
) -> Vec<Entry> {
    const PREFERRED: [&str; 7] = [
        "vde-tasks",
        "org.kde.plasma-systemmonitor",
        "org.gnome.SystemMonitor",
        "io.missioncenter.MissionCenter",
        "net.nokyan.Resources",
        "org.kde.ksysguard",
        "xfce4-taskmanager",
    ];
    const IN_A_TERMINAL: [&str; 3] = ["btop", "htop", "top"];

    let listed: Vec<Entry> = entries
        .iter()
        .filter(|entry| entry.kind == Kind::Monitor)
        .cloned()
        .collect();
    let only_on_the_path: Vec<Entry> = IN_A_TERMINAL
        .into_iter()
        .filter(|program| listed.iter().all(|entry| entry.id != *program))
        .filter(|program| is_installed(program))
        .map(|program| Entry {
            kind: Kind::Monitor,
            is_in_a_terminal: true,
            ..Entry::of_a_command(program.to_owned(), program.to_owned())
        })
        .collect();

    let mut managers: Vec<Entry> = listed
        .into_iter()
        .chain(only_on_the_path)
        .filter(|entry| has_a_terminal || !entry.is_in_a_terminal)
        .collect();
    let place_in = |order: &[&str], id: &str| {
        order
            .iter()
            .position(|known| *known == id)
            .unwrap_or(order.len())
    };

    managers.sort_by_cached_key(|entry| {
        (
            entry.is_in_a_terminal,
            place_in(&PREFERRED, &entry.id),
            place_in(&IN_A_TERMINAL, &entry.id),
            entry.name.to_lowercase(),
        )
    });
    managers
}

#[cfg(test)]
mod tests {
    use super::{ranked, task_manager};
    use crate::entry::{Entry, Person};

    fn program(id: &str, categories: &str, more: &str) -> Entry {
        let text = format!(
            "[Desktop Entry]\nType=Application\nName={id}\nExec={id}\nCategories={categories}\n{more}"
        );

        Entry::read(id, &text, &Person::default()).unwrap()
    }

    fn ids(managers: &[Entry]) -> Vec<&str> {
        managers.iter().map(|manager| manager.id.as_str()).collect()
    }

    #[test]
    fn a_program_that_watches_the_system_is_taken_before_one_in_a_terminal() {
        let entries = [
            program("htop", "System;Monitor;", "Terminal=true\n"),
            program("acme-watcher", "System;Monitor;", ""),
            program("org.gnome.SystemMonitor", "System;Monitor;", ""),
            program("org.kde.plasma-systemmonitor", "Qt;System;Monitor;", ""),
            program("screen-tool", "Monitor;Utility;", ""),
            program("files", "System;FileManager;", ""),
        ];

        let managers = ranked(&entries, true, |program| program != "btm");

        assert_eq!(
            ids(&managers),
            [
                "org.kde.plasma-systemmonitor",
                "org.gnome.SystemMonitor",
                "acme-watcher",
                "btop",
                "htop",
                "top",
            ]
        );
        assert!(managers[3].is_in_a_terminal);
    }

    #[test]
    fn without_a_terminal_only_what_shows_a_window_can_be_the_task_manager() {
        let entries = [program("htop", "System;Monitor;", "Terminal=true\n")];

        assert!(ranked(&entries, false, |_| true).is_empty());
        assert!(ranked(&[], true, |_| false).is_empty());
    }

    #[test]
    fn what_the_person_chose_is_taken_while_it_is_installed() {
        let managers = ranked(&[], true, |program| program != "top");
        let chosen =
            |id: Option<&str>| task_manager(&managers, id).map(|manager| manager.id.as_str());

        assert_eq!(chosen(None), Some("btop"));
        assert_eq!(chosen(Some("htop")), Some("htop"));
        assert_eq!(chosen(Some("gone")), Some("btop"));
        assert_eq!(task_manager(&[], Some("htop")), None);
    }
}
