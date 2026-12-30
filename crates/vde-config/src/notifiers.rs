use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use crate::written::replaced;

const FILE: &str = "vde/notifiers";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notifiers {
    programs: Vec<String>,
}

impl Notifiers {
    pub fn place() -> Option<PathBuf> {
        let absolute = |name| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };

        absolute("XDG_STATE_HOME")
            .or_else(|| absolute("HOME").map(|home| home.join(".local/state")))
            .map(|folder| folder.join(FILE))
    }

    pub fn load() -> Self {
        Self::place()
            .map(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Self {
        fs::read_to_string(path)
            .map(|text| Self::read(&text))
            .unwrap_or_default()
    }

    pub fn all(&self) -> &[String] {
        &self.programs
    }

    pub fn contains(&self, program: &str) -> bool {
        let program = program.trim();

        !program.is_empty()
            && self
                .programs
                .iter()
                .any(|known| known.eq_ignore_ascii_case(program))
    }

    pub fn add(&mut self, program: &str) -> bool {
        const MOST: usize = 200;
        const LONGEST: usize = 200;

        let program = program.trim();
        let is_a_name = !program.is_empty()
            && program.len() <= LONGEST
            && !program.chars().any(char::is_control);

        if !is_a_name || self.programs.len() >= MOST || self.contains(program) {
            return false;
        }

        self.programs.push(program.to_owned());
        self.programs
            .sort_by_cached_key(|known| known.to_lowercase());
        true
    }

    pub fn remember_in(path: &Path, program: &str) -> io::Result<bool> {
        let mut notifiers = Self::load_from(path);

        if !notifiers.add(program) {
            return Ok(false);
        }

        replaced(path, &notifiers.written())?;
        Ok(true)
    }

    fn read(text: &str) -> Self {
        let mut notifiers = Self::default();

        for line in text.lines() {
            notifiers.add(line);
        }

        notifiers
    }

    fn written(&self) -> String {
        if self.programs.is_empty() {
            String::new()
        } else {
            self.programs.join("\n") + "\n"
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process, thread};

    use super::Notifiers;

    #[test]
    fn programs_that_sent_notifications_are_remembered_once_and_kept_in_order() {
        let folder = env::temp_dir().join(format!(
            "vde-notifiers-{}-{:?}",
            process::id(),
            thread::current().id()
        ));
        let path = folder.join("vde/notifiers");

        assert!(Notifiers::remember_in(&path, "Mail").unwrap());
        assert!(Notifiers::remember_in(&path, "Chat").unwrap());
        assert!(!Notifiers::remember_in(&path, "mail").unwrap());
        assert!(!Notifiers::remember_in(&path, "bad\tname").unwrap());
        assert!(!Notifiers::remember_in(&path, "   ").unwrap());
        assert!(!Notifiers::remember_in(&path, &"long".repeat(100)).unwrap());

        let loaded = Notifiers::load_from(&path);

        assert_eq!(loaded.all(), ["Chat", "Mail"]);
        assert!(loaded.contains("CHAT"));
        assert!(!loaded.contains("Notes"));

        fs::remove_dir_all(&folder).unwrap();

        let mut many = Notifiers::default();

        for number in 0..1000 {
            many.add(&number.to_string());
        }

        assert_eq!(many.all().len(), 200);
    }
}
