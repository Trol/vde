use std::{env, path::Path};

use vde_programs::Entry;

use crate::opening::quoted;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed {
    pub command: String,
    pub is_in_a_terminal: bool,
}

impl Typed {
    pub(crate) fn understood(typed: &str) -> Option<Self> {
        const SHORTEST: usize = 2;

        let command = typed.trim();
        let program = command.split_whitespace().next()?;

        if program.chars().count() < SHORTEST {
            return None;
        }

        let program = match program.strip_prefix("~/") {
            Some(below) => env::home_dir()?.join(below).display().to_string(),
            None => program.to_owned(),
        };

        vde_programs::can_run(&program).then(|| Self {
            command: command.to_owned(),
            is_in_a_terminal: true,
        })
    }

    pub(crate) fn both_ways(&self, programs: &[Entry]) -> [Self; 2] {
        let shows_a_window = programs
            .iter()
            .filter(|entry| !entry.is_in_a_terminal)
            .any(|entry| begun_by(&entry.command) == begun_by(&self.command));
        let way = |is_in_a_terminal| Self {
            is_in_a_terminal,
            ..self.clone()
        };

        [way(!shows_a_window), way(shows_a_window)]
    }

    pub fn entry(&self) -> Entry {
        const AND_STAYS: &str = "; exec \"${SHELL:-sh}\"";

        let stays = if self.is_in_a_terminal { AND_STAYS } else { "" };
        let said = quoted(&format!("{}{stays}", self.command));
        let name = begun_by(&self.command).unwrap_or_default().to_owned();

        Entry {
            is_in_a_terminal: self.is_in_a_terminal,
            ..Entry::of_a_command(name, format!("sh -c {said}"))
        }
    }
}

fn begun_by(command: &str) -> Option<&str> {
    let program = command.split_whitespace().next()?;

    Path::new(program.trim_matches('"')).file_name()?.to_str()
}

#[cfg(test)]
mod tests {
    use vde_programs::Entry;

    use super::Typed;

    fn entry(command: &str, is_in_a_terminal: bool) -> Entry {
        Entry {
            is_in_a_terminal,
            ..Entry::of_a_command(command.to_owned(), command.to_owned())
        }
    }

    #[test]
    fn only_what_begins_with_a_program_is_a_command() {
        assert!(Typed::understood("ls -la").is_some());
        assert!(Typed::understood("/bin/sh").is_some());
        assert!(Typed::understood("no-such-program-here -x").is_none());
        assert!(Typed::understood("/etc/passwd").is_none());
        assert!(Typed::understood("[").is_none());
        assert!(Typed::understood("  ").is_none());
    }

    #[test]
    fn what_shows_a_window_is_run_without_a_terminal_first() {
        let programs = [entry("/usr/bin/browser %U", false), entry("top", true)];
        let first = |command: &str| {
            let typed = Typed {
                command: command.to_owned(),
                is_in_a_terminal: true,
            };

            typed.both_ways(&programs)[0].is_in_a_terminal
        };

        assert!(!first("browser --private"));
        assert!(first("top"));
        assert!(first("ls"));
    }

    #[test]
    fn a_command_is_handed_to_the_shell_whole_and_a_terminal_stays_open_after_it() {
        let typed = Typed {
            command: "echo \"a b\" | tr a \\\\".to_owned(),
            is_in_a_terminal: false,
        };
        let in_a_terminal = Typed {
            is_in_a_terminal: true,
            ..typed.clone()
        };

        assert_eq!(typed.entry().command, r#"sh -c "echo \"a b\" | tr a \\\\""#);
        assert!(in_a_terminal.entry().is_in_a_terminal);
        assert!(
            in_a_terminal
                .entry()
                .command
                .ends_with(r#"; exec \"${SHELL:-sh}\"""#)
        );
    }
}
