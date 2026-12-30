use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use vde_core::Secret;

use crate::error::{Error, Result};

const RIGHT: i32 = 0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub name: String,
    pub called: String,
}

#[derive(Clone, Debug)]
pub struct Checker {
    program: PathBuf,
    pub person: Person,
}

impl Person {
    fn here() -> Result<Self> {
        let person = rustix::process::getuid().as_raw();
        let known = fs::read_to_string("/etc/passwd").unwrap_or_default();

        Self::numbered(person, &known).ok_or(Error::Nobody { person })
    }

    fn numbered(person: u32, known: &str) -> Option<Self> {
        known.lines().find_map(|line| {
            let mut parts = line.split(':');

            let name = parts.next()?;
            let number = parts.nth(1)?;
            let called = parts.nth(1)?.split(',').next()?.trim();

            (number.parse() == Ok(person)).then(|| Self {
                name: name.to_owned(),
                called: if called.is_empty() { name } else { called }.to_owned(),
            })
        })
    }
}

impl Checker {
    #[cfg(test)]
    pub const fn with(program: PathBuf, person: Person) -> Self {
        Self { program, person }
    }

    pub fn found() -> Result<Self> {
        const PLACES: [&str; 5] = [
            "/usr/bin/unix_chkpwd",
            "/usr/sbin/unix_chkpwd",
            "/sbin/unix_chkpwd",
            "/usr/lib/security/unix_chkpwd",
            "/run/wrappers/bin/unix_chkpwd",
        ];

        let program = PLACES
            .iter()
            .map(Path::new)
            .find(|path| path.is_file())
            .ok_or(Error::NoChecker)?;
        let checker = Self {
            program: program.to_path_buf(),
            person: Person::here()?,
        };

        match checker.asked("chkexpiry", None)? {
            RIGHT => Ok(checker),
            said => Err(Error::NotKnown {
                name: checker.person.name,
                said,
            }),
        }
    }

    pub fn is_right(&self, password: &Secret) -> Result<bool> {
        Ok(self.asked("nullok", Some(password))? == RIGHT)
    }

    fn asked(&self, about: &str, password: Option<&Secret>) -> Result<i32> {
        const KILLED: i32 = -1;

        let refused = |source| Error::NotAsked { source };
        let mut child = Command::new(&self.program)
            .args([&self.person.name, about])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(refused)?;

        if let (Some(mut stdin), Some(password)) = (child.stdin.take(), password) {
            let _ = stdin
                .write_all(password.reveal().as_bytes())
                .and_then(|()| stdin.write_all(&[0]));
        }

        let ended = child.wait().map_err(refused)?;

        Ok(ended.code().unwrap_or(KILLED))
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process};

    use vde_core::Secret;

    use super::{Checker, Person};

    fn checker(name: &str, script: &str) -> (Checker, PathBuf) {
        let folder = std::env::temp_dir().join(format!("vde-lock-{name}-{}", process::id()));
        let program = folder.join("checker");

        fs::create_dir_all(&folder).unwrap();
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();

        let person = Person {
            name: "someone".to_owned(),
            called: "Some One".to_owned(),
        };

        (Checker { program, person }, folder)
    }

    #[test]
    fn a_person_is_known_by_their_number_and_called_by_their_name() {
        let known = "root:x:0:0::/root:/bin/sh\n\
                     someone:x:1000:1000:Some One,,,:/home/someone:/bin/sh\n\
                     other:x:1001:1001::/home/other:/bin/sh\n";
        let called = |number| Person::numbered(number, known).map(|person| person.called);

        assert_eq!(called(1000).as_deref(), Some("Some One"));
        assert_eq!(called(1001).as_deref(), Some("other"));
        assert_eq!(called(7), None);
    }

    #[test]
    fn a_password_is_right_only_when_the_checker_says_so() {
        let (checker, folder) = checker(
            "right",
            r#"[ "$1 $2" = "someone nullok" ] && [ "$(tr -d '\0')" = "it's me" ]"#,
        );

        assert!(checker.is_right(&Secret::of("it's me")).unwrap());
        assert!(!checker.is_right(&Secret::of("it's not")).unwrap());
        assert!(!checker.is_right(&Secret::default()).unwrap());

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_checker_that_is_killed_says_nothing_is_right() {
        let (checker, folder) = checker("killed", "kill -9 $$");

        assert!(!checker.is_right(&Secret::of("it's me")).unwrap());

        fs::remove_dir_all(folder).unwrap();
    }
}
