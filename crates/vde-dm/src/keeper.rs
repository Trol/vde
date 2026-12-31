use std::{
    collections::HashMap,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use vde_greet::{Authenticator, Refusal, Secret, Step};
use vde_password::{Checker, People, Standing, waits_after};

#[derive(Clone, Copy, Debug)]
struct Guesses {
    wrong: u32,
    again_at: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct Granted(Arc<Mutex<Secret>>);

pub struct Keeper {
    checker: Checker,
    known: fn() -> People,
    asked_for: Option<String>,
    guesses: HashMap<Option<String>, Guesses>,
    wrong_takes: Duration,
    granted_by: Granted,
}

impl Granted {
    pub fn taken(&self) -> Secret {
        std::mem::take(&mut self.0.lock())
    }
}

impl Keeper {
    pub fn new(checker: Checker, known: fn() -> People) -> Self {
        const WRONG_TAKES: Duration = Duration::from_millis(700);

        Self {
            checker,
            known,
            asked_for: None,
            guesses: HashMap::new(),
            wrong_takes: WRONG_TAKES,
            granted_by: Granted::default(),
        }
    }

    pub fn granted_by(&self) -> Granted {
        self.granted_by.clone()
    }

    fn guessed_wrong(&mut self, who: Option<String>, now: Instant) -> Refusal {
        const FREE: u32 = 2;

        let guesses = self.guesses.entry(who).or_insert(Guesses {
            wrong: 0,
            again_at: now,
        });

        guesses.wrong = guesses.wrong.saturating_add(1);

        let again_in = guesses
            .wrong
            .checked_sub(FREE + 1)
            .map_or(Duration::ZERO, |beyond| waits_after(beyond + 1));

        guesses.again_at = now + again_in;
        Refusal::Wrong { again_in }
    }

    fn is_granted(&mut self, name: &str, secret: &Secret, now: Instant) -> Result<(), Refusal> {
        let known = (self.known)()
            .named(name)
            .filter(|person| person.may_log_in())
            .map(|person| person.name.clone());
        let again_in = self.guesses.get(&known).map_or(Duration::ZERO, |guesses| {
            guesses.again_at.saturating_duration_since(now)
        });

        if !again_in.is_zero() {
            return Err(Refusal::TooSoon { again_in });
        }

        let is_right = known
            .as_ref()
            .map_or(Ok(false), |name| self.checker.is_right(name, secret))
            .map_err(cannot_be_checked)?;
        let Some(name) = known.clone().filter(|_| is_right) else {
            return Err(self.guessed_wrong(known, now));
        };

        self.guesses.remove(&known);

        match self.checker.standing_of(&name).map_err(cannot_be_checked)? {
            Standing::Open => Ok(()),
            Standing::MustChangeThePassword => Err(Refusal::MustChangeThePassword),
            Standing::HasExpired => Err(Refusal::HasExpired),

            Standing::Unknown { said } => {
                tracing::error!(said, "unix_chkpwd does not say how the account stands");
                Err(Refusal::CannotBeChecked)
            }
        }
    }
}

impl Authenticator for Keeper {
    fn begin(&mut self, user: &str) -> Step {
        self.asked_for = Some(user.to_owned());
        self.granted_by.taken();

        Step::Ask {
            prompt: "Password".to_owned(),
            is_hidden: true,
        }
    }

    fn answer(&mut self, secret: &Secret) -> Step {
        let began = Instant::now();
        let name = self.asked_for.take().unwrap_or_default();

        match self.is_granted(&name, secret, began) {
            Ok(()) => {
                *self.granted_by.0.lock() = secret.clone();
                Step::Granted
            }

            Err(refusal) => {
                if matches!(refusal, Refusal::Wrong { .. }) {
                    thread::sleep(self.wrong_takes.saturating_sub(began.elapsed()));
                }

                Step::Refused(refusal)
            }
        }
    }

    fn cancel(&mut self) {
        self.asked_for = None;
        self.granted_by.taken();
    }
}

fn cannot_be_checked(error: vde_password::Error) -> Refusal {
    tracing::error!(
        error = &error as &dyn std::error::Error,
        "no password can be checked"
    );
    Refusal::CannotBeChecked
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        os::unix::fs::PermissionsExt,
        path::PathBuf,
        process,
        time::{Duration, Instant},
    };

    use vde_greet::{Authenticator, Refusal, Secret};
    use vde_password::{Checker, People};

    use super::Keeper;

    fn keeper(name: &str) -> (Keeper, PathBuf) {
        let folder = env::temp_dir().join(format!("vde-keeper-{name}-{}", process::id()));
        let program = folder.join("checker");

        fs::create_dir_all(&folder).unwrap();
        fs::write(
            &program,
            r#"#!/bin/sh
case "$1 $2" in
    "gone chkexpiry") exit 13 ;;
    "old chkexpiry") exit 12 ;;
    *chkexpiry) exit 0 ;;
    *) [ "$(tr -d '\0')" = right ] ;;
esac
"#,
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();

        let known = || {
            People::read(
                "root:x:0:0::/root:/bin/sh\n\
                 ada:x:1000:1000::/home/ada:/bin/sh\n\
                 gone:x:1001:1001::/home/gone:/bin/sh\n\
                 old:x:1002:1002::/home/old:/bin/sh\n",
            )
        };

        (Keeper::new(Checker::with(program), known), folder)
    }

    #[test]
    fn only_a_person_with_the_right_password_and_an_open_account_gets_in() {
        let (mut keeper, folder) = keeper("in");
        let now = Instant::now();

        let mut tried = |name: &str, typed: &str| keeper.is_granted(name, &Secret::of(typed), now);

        assert_eq!(tried("ada", "right"), Ok(()));
        assert!(matches!(tried("ada", "left"), Err(Refusal::Wrong { .. })));
        assert!(matches!(tried("root", "right"), Err(Refusal::Wrong { .. })));
        assert_eq!(tried("gone", "right"), Err(Refusal::HasExpired));
        assert_eq!(tried("old", "right"), Err(Refusal::MustChangeThePassword));
        assert!(matches!(tried("gone", "left"), Err(Refusal::Wrong { .. })));

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn guessing_for_one_person_is_slowed_down_and_does_not_keep_another_out() {
        let (mut keeper, folder) = keeper("slow");
        let now = Instant::now();
        let wrong = Secret::of("left");
        let right = Secret::of("right");

        let waits: Vec<Duration> = (0..3)
            .map(|_| match keeper.is_granted("ada", &wrong, now) {
                Err(Refusal::Wrong { again_in }) => again_in,
                other => panic!("{other:?}"),
            })
            .collect();

        assert_eq!(waits[..2], [Duration::ZERO; 2]);
        assert_eq!(waits[2], Duration::from_secs(1));
        assert!(matches!(
            keeper.is_granted("ada", &right, now),
            Err(Refusal::TooSoon { .. })
        ));
        assert_eq!(
            keeper.is_granted("old", &right, now),
            Err(Refusal::MustChangeThePassword)
        );
        assert_eq!(
            keeper.is_granted("ada", &right, now + Duration::from_secs(1)),
            Ok(())
        );
        assert!(keeper.guesses.is_empty());

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn names_that_nobody_has_share_one_count_and_are_told_nothing() {
        let (mut keeper, folder) = keeper("strangers");
        let now = Instant::now();

        for name in ["eve", "-x", "", "../ada"] {
            let refused = keeper.is_granted(name, &Secret::of("right"), now);

            assert!(matches!(
                refused,
                Err(Refusal::Wrong { .. } | Refusal::TooSoon { .. })
            ));
        }

        assert_eq!(keeper.guesses.len(), 1);

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_password_that_let_somebody_in_is_handed_on_once_and_never_a_wrong_one() {
        let (mut keeper, folder) = keeper("handed");
        let granted_by = keeper.granted_by();

        keeper.wrong_takes = Duration::ZERO;

        for (typed, handed_on) in [("left", ""), ("right", "right")] {
            keeper.begin("ada");
            keeper.answer(&Secret::of(typed));

            assert_eq!(granted_by.taken().reveal(), handed_on);
        }

        assert!(granted_by.taken().is_empty());

        keeper.begin("ada");
        keeper.answer(&Secret::of("right"));
        keeper.cancel();

        assert!(granted_by.taken().is_empty());

        fs::remove_dir_all(folder).unwrap();
    }
}
