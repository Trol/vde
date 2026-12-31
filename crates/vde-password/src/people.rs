use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::error::{Error, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub name: String,
    pub called: String,
    pub shell: PathBuf,
    pub number: u32,
}

#[derive(Clone, Debug, Default)]
pub struct People(Vec<Person>);

impl Person {
    fn read(line: &str) -> Option<Self> {
        let mut parts = line.split(':');

        let name = parts.next().filter(|name| !name.is_empty())?;
        let number = parts.nth(1)?.parse().ok()?;
        let called = parts.nth(1)?.split(',').next()?.trim();
        let shell = parts.nth(1)?.trim();

        Some(Self {
            name: name.to_owned(),
            called: if called.is_empty() { name } else { called }.to_owned(),
            shell: PathBuf::from(if shell.is_empty() { "/bin/sh" } else { shell }),
            number,
        })
    }

    pub fn may_log_in(&self) -> bool {
        const FIRST: u32 = 1000;
        const LAST: u32 = 60_000;
        const SHELLS_OF_NOBODY: [&str; 4] = ["nologin", "false", "true", "git-shell"];

        let has_a_shell = self
            .shell
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| !SHELLS_OF_NOBODY.contains(&name));

        (FIRST..=LAST).contains(&self.number) && has_a_shell
    }
}

pub fn picture_of(name: &str) -> Option<PathBuf> {
    const PICTURES: &str = "/var/lib/AccountsService/icons";

    let is_a_name = !name.is_empty() && !name.contains('/') && !name.starts_with('.');
    let picture = Path::new(PICTURES).join(name);

    (is_a_name && picture.is_file()).then_some(picture)
}

pub fn administrators(groups: &str) -> impl Iterator<Item = &str> {
    const OF_ADMINISTRATORS: [&str; 2] = ["wheel", "sudo"];

    groups.lines().flat_map(|line| {
        let mut parts = line.split(':');

        let is_of_them = parts
            .next()
            .is_some_and(|group| OF_ADMINISTRATORS.contains(&group));
        let members = parts.nth(2).filter(|_| is_of_them).unwrap_or_default();

        members
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
    })
}

impl People {
    pub fn here() -> Result<Self> {
        fs::read("/etc/passwd")
            .map(|known| Self::read(&String::from_utf8_lossy(&known)))
            .map_err(|source| Error::NoPeople { source })
    }

    pub fn read(known: &str) -> Self {
        Self(known.lines().filter_map(Person::read).collect())
    }

    pub fn who_runs_this() -> Result<Person> {
        let person = rustix::process::getuid().as_raw();

        Self::here()?
            .0
            .into_iter()
            .find(|known| known.number == person)
            .ok_or(Error::Nobody { person })
    }

    pub fn named(&self, name: &str) -> Option<&Person> {
        self.0.iter().find(|person| person.name == name)
    }

    pub fn who_may_log_in(&self) -> impl Iterator<Item = &Person> {
        self.0.iter().filter(|person| person.may_log_in())
    }
}

#[cfg(test)]
mod tests {
    use super::{People, administrators, picture_of};

    #[test]
    fn administrators_are_those_of_the_groups_that_may_do_anything() {
        let groups = "root:x:0:\nwheel:x:998:someone, other\nsudo:x:27:third\naudio:x:29:guest\n";

        assert_eq!(
            administrators(groups).collect::<Vec<_>>(),
            ["someone", "other", "third"]
        );
    }

    #[test]
    fn a_picture_is_looked_for_by_a_name_and_never_by_a_path() {
        for name in ["", "..", "../../etc/passwd", "a/b"] {
            assert_eq!(picture_of(name), None, "{name}");
        }
    }

    const KNOWN: &str = "root:x:0:0::/root:/bin/sh\n\
                         someone:x:1000:1000:Some One,,,:/home/someone:/bin/fish\n\
                         other:x:1001:1001::/home/other:\n\
                         guest:x:1002:1002::/:/usr/bin/nologin\n\
                         git:x:1003:1003::/srv/git:/usr/bin/git-shell\n\
                         broken:x\n\
                         nobody:x:65534:65534::/:/usr/bin/sh\n";

    #[test]
    fn a_person_is_called_by_their_name_or_else_by_that_of_their_account() {
        let people = People::read(KNOWN);
        let known: Vec<(&str, &str)> = people
            .who_may_log_in()
            .map(|person| (person.called.as_str(), person.shell.to_str().unwrap()))
            .collect();

        assert_eq!(known, [("Some One", "/bin/fish"), ("other", "/bin/sh")]);
    }

    #[test]
    fn neither_root_nor_a_service_nor_who_has_no_shell_logs_in() {
        let people = People::read(KNOWN);

        for name in ["root", "guest", "git", "nobody"] {
            assert!(!people.named(name).unwrap().may_log_in(), "{name}");
        }

        assert_eq!(people.named("broken"), None);
    }
}
