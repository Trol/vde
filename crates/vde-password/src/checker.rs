use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use vde_core::Secret;

use crate::error::{Error, Result};

const RIGHT: i32 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Open,
    MustChangeThePassword,
    HasExpired,
    Unknown { said: i32 },
}

#[derive(Clone, Debug)]
pub struct Checker {
    program: PathBuf,
}

impl Checker {
    pub const fn with(program: PathBuf) -> Self {
        Self { program }
    }

    pub fn found() -> Result<Self> {
        const PLACES: [&str; 5] = [
            "/usr/bin/unix_chkpwd",
            "/usr/sbin/unix_chkpwd",
            "/sbin/unix_chkpwd",
            "/usr/lib/security/unix_chkpwd",
            "/run/wrappers/bin/unix_chkpwd",
        ];

        PLACES
            .iter()
            .map(Path::new)
            .find(|path| path.is_file())
            .map(|path| Self::with(path.to_path_buf()))
            .ok_or(Error::NoChecker)
    }

    pub fn standing_of(&self, name: &str) -> Result<Standing> {
        const PASSWORD_HAS_RUN_OUT: i32 = 12;
        const ACCOUNT_HAS_RUN_OUT: i32 = 13;
        const TOKEN_HAS_RUN_OUT: i32 = 27;

        Ok(match self.asked(name, "chkexpiry", None)? {
            RIGHT => Standing::Open,
            PASSWORD_HAS_RUN_OUT | TOKEN_HAS_RUN_OUT => Standing::MustChangeThePassword,
            ACCOUNT_HAS_RUN_OUT => Standing::HasExpired,
            said => Standing::Unknown { said },
        })
    }

    pub fn is_right(&self, name: &str, password: &Secret) -> Result<bool> {
        Ok(self.asked(name, "nullok", Some(password))? == RIGHT)
    }

    fn asked(&self, name: &str, about: &str, password: Option<&Secret>) -> Result<i32> {
        const KILLED: i32 = -1;

        let refused = |source| Error::NotAsked { source };
        let mut child = Command::new(&self.program)
            .args([name, about])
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

pub fn waits_after(wrong: u32) -> Duration {
    const FIRST: Duration = Duration::from_millis(500);
    const LONGEST: Duration = Duration::from_secs(15);

    FIRST
        .saturating_mul(2_u32.saturating_pow(wrong))
        .min(LONGEST)
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process, time::Duration};

    use vde_core::Secret;

    use super::{Checker, Standing, waits_after};

    fn checker(name: &str, script: &str) -> (Checker, PathBuf) {
        let folder = std::env::temp_dir().join(format!("vde-password-{name}-{}", process::id()));
        let program = folder.join("checker");

        fs::create_dir_all(&folder).unwrap();
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();

        (Checker::with(program), folder)
    }

    #[test]
    fn a_password_is_right_only_when_the_checker_says_so() {
        let (checker, folder) = checker(
            "right",
            r#"[ "$1 $2" = "someone nullok" ] && [ "$(tr -d '\0')" = "it's me" ]"#,
        );
        let is_right = |typed: &str| checker.is_right("someone", &Secret::of(typed)).unwrap();

        assert!(is_right("it's me"));
        assert!(!is_right("it's not"));
        assert!(!is_right(""));

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_checker_that_is_killed_says_nothing_is_right() {
        let (checker, folder) = checker("killed", "kill -9 $$");

        assert!(!checker.is_right("someone", &Secret::of("it's me")).unwrap());

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_account_that_ran_out_is_told_from_a_password_that_did() {
        let (checker, folder) = checker(
            "standing",
            r#"case "$1 $2" in "open chkexpiry") ;; old*) exit 12 ;; gone*) exit 13 ;; *) exit 10 ;; esac"#,
        );
        let standing = |name| checker.standing_of(name).unwrap();

        assert_eq!(standing("open"), Standing::Open);
        assert_eq!(standing("old"), Standing::MustChangeThePassword);
        assert_eq!(standing("gone"), Standing::HasExpired);
        assert_eq!(standing("stranger"), Standing::Unknown { said: 10 });

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn guessing_gets_slower_and_never_endless() {
        assert_eq!(waits_after(0), Duration::from_millis(500));
        assert_eq!(waits_after(2), Duration::from_secs(2));
        assert_eq!(waits_after(5), Duration::from_secs(15));
        assert_eq!(waits_after(500), Duration::from_secs(15));
    }
}
