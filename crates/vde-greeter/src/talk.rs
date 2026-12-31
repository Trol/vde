use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use vde_core::Secret;
use vde_greet::{DOOR, Error, Refusal, Reply, Request, Welcome, Wire};

#[derive(Clone, Debug)]
pub struct Attempt {
    pub user: String,
    pub password: Secret,
    pub desktop: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    Welcome(Welcome),
    Refused(Refusal),
    NoSuchDesktop,
    Begins,
    Lost,
}

#[derive(Clone, Debug)]
pub struct Talk(Sender<Attempt>);

impl Talk {
    pub fn begun(told: impl Fn(Told) + Send + 'static) -> Self {
        let (asks, asked) = channel();

        thread::spawn(move || {
            let ended = UnixStream::connect(DOOR)
                .map_err(|source| Error::Broken { source })
                .and_then(|stream| held(Wire::over(stream), &asked, &told));

            if let Err(error) = ended {
                eprintln!("vde-greeter: nobody can be let in: {error}");
                told(Told::Lost);
            }
        });

        Self(asks)
    }

    pub fn attempt(&self, attempt: Attempt) {
        let _ = self.0.send(attempt);
    }

    #[cfg(test)]
    pub const fn heard_by(asks: Sender<Attempt>) -> Self {
        Self(asks)
    }
}

fn held(
    mut wire: Wire<impl Read + Write>,
    asked: &Receiver<Attempt>,
    told: &impl Fn(Told),
) -> Result<(), Error> {
    told(Told::Welcome(wire.hear()?));

    for attempt in asked {
        let answer = tried(&mut wire, attempt)?;
        let is_over = answer == Told::Begins;

        told(answer);

        if is_over {
            break;
        }
    }

    Ok(())
}

fn tried(wire: &mut Wire<impl Read + Write>, attempt: Attempt) -> Result<Told, Error> {
    let Attempt {
        user,
        password,
        desktop,
    } = attempt;

    let mut answer_to = |request: &Request| {
        wire.say(request)?;
        wire.hear::<Reply>()
    };

    let mut reply = answer_to(&Request::Begin { user })?;

    if matches!(reply, Reply::Ask { .. }) {
        reply = answer_to(&Request::Answer(password))?;
    }

    if reply == Reply::Granted {
        reply = answer_to(&Request::Start { desktop })?;
    }

    match reply {
        Reply::Starting => Ok(Told::Begins),
        Reply::Refused(why) => Ok(Told::Refused(why)),

        Reply::NoSuchDesktop => {
            answer_to(&Request::Cancel)?;

            Ok(Told::NoSuchDesktop)
        }

        Reply::Ask { .. } | Reply::Granted | Reply::Cancelled | Reply::OutOfTurn => {
            Err(Error::Broken {
                source: io::ErrorKind::InvalidData.into(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        os::unix::net::UnixStream,
        sync::mpsc::{Receiver, Sender, channel},
        thread,
        time::Duration,
    };

    use vde_core::Secret;
    use vde_greet::{Authenticator, Error, Launcher, Login, Refusal, Reply, Step, Welcome, Wire};

    use super::{Attempt, Told, held};

    const AGAIN: Refusal = Refusal::Wrong {
        again_in: Duration::ZERO,
    };

    struct OnePassword;

    struct OneDesktop;

    impl Authenticator for OnePassword {
        fn begin(&mut self, _: &str) -> Step {
            Step::Ask {
                prompt: "Password".to_owned(),
                is_hidden: true,
            }
        }

        fn answer(&mut self, secret: &Secret) -> Step {
            if secret.reveal() == "right" {
                Step::Granted
            } else {
                Step::Refused(AGAIN)
            }
        }

        fn cancel(&mut self) {}
    }

    impl Launcher for OneDesktop {
        fn start(&mut self, _: &str, desktop: &str) -> bool {
            desktop == "vde"
        }
    }

    fn at_a_door() -> (Sender<Attempt>, Receiver<Told>) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let (asks, asked) = channel();
        let (tells, told) = channel();

        thread::spawn(move || -> Result<(), Error> {
            let mut wire = Wire::over(theirs);
            let mut login = Login::new(OnePassword, OneDesktop);

            wire.say(&Welcome::default())?;

            loop {
                let reply: Reply = login.told(wire.hear()?);

                wire.say(&reply)?;
            }
        });
        thread::spawn(move || {
            held(Wire::over(ours), &asked, &|answer| {
                let _ = tells.send(answer);
            })
        });

        assert_eq!(told.recv().unwrap(), Told::Welcome(Welcome::default()));

        (asks, told)
    }

    fn attempt(password: &str, desktop: &str) -> Attempt {
        Attempt {
            user: "ada".to_owned(),
            password: Secret::of(password),
            desktop: desktop.to_owned(),
        }
    }

    #[test]
    fn one_can_try_again_after_a_wrong_password_and_after_a_desktop_that_is_gone() {
        let (asks, told) = at_a_door();

        for (password, desktop, answer) in [
            ("left", "vde", Told::Refused(AGAIN)),
            ("right", "gone", Told::NoSuchDesktop),
            ("left", "vde", Told::Refused(AGAIN)),
            ("right", "vde", Told::Begins),
        ] {
            asks.send(attempt(password, desktop)).unwrap();

            assert_eq!(told.recv().unwrap(), answer);
        }
    }
}
