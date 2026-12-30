use vde_core::Secret;

use crate::message::{Reply, Request};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Ask { prompt: String, is_hidden: bool },
    Granted,
    Refused,
}

pub trait Authenticator {
    fn begin(&mut self, user: &str) -> Step;

    fn answer(&mut self, secret: &Secret) -> Step;

    fn cancel(&mut self);
}

pub trait Launcher {
    fn start(&mut self, user: &str, session: &str);
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Idle,
    Asking {
        user: String,
    },
    Granted {
        user: String,
    },
}

pub struct Login<A, L> {
    authenticator: A,
    launcher: L,
    state: State,
}

impl<A: Authenticator, L: Launcher> Login<A, L> {
    pub fn new(authenticator: A, launcher: L) -> Self {
        Self {
            authenticator,
            launcher,
            state: State::Idle,
        }
    }

    pub fn told(&mut self, request: Request) -> Reply {
        match (std::mem::take(&mut self.state), request) {
            (State::Idle, Request::Begin { user }) => {
                let step = self.authenticator.begin(&user);

                self.stepped(user, step)
            }

            (State::Asking { user }, Request::Answer(secret)) => {
                let step = self.authenticator.answer(&secret);

                self.stepped(user, step)
            }

            (State::Granted { user }, Request::Start { session }) => {
                self.launcher.start(&user, &session);

                Reply::Starting
            }

            (State::Idle, Request::Cancel) => Reply::Cancelled,

            (_, Request::Cancel) => {
                self.authenticator.cancel();

                Reply::Cancelled
            }

            (State::Idle, _) => Reply::OutOfTurn,

            _ => {
                self.authenticator.cancel();

                Reply::OutOfTurn
            }
        }
    }

    fn stepped(&mut self, user: String, step: Step) -> Reply {
        match step {
            Step::Ask { prompt, is_hidden } => {
                self.state = State::Asking { user };

                Reply::Ask { prompt, is_hidden }
            }

            Step::Granted => {
                self.state = State::Granted { user };

                Reply::Granted
            }

            Step::Refused => Reply::Refused,
        }
    }
}

#[cfg(test)]
mod tests {
    use vde_core::Secret;

    use super::{Authenticator, Launcher, Login, Step};
    use crate::message::{Reply, Request};

    struct OnePassword;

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
                Step::Refused
            }
        }

        fn cancel(&mut self) {}
    }

    #[derive(Default)]
    struct Started(Vec<(String, String)>);

    impl Launcher for Started {
        fn start(&mut self, user: &str, session: &str) {
            self.0.push((user.to_owned(), session.to_owned()));
        }
    }

    fn login() -> Login<OnePassword, Started> {
        Login::new(OnePassword, Started::default())
    }

    fn begin() -> Request {
        Request::Begin {
            user: "ada".to_owned(),
        }
    }

    fn answer(typed: &str) -> Request {
        Request::Answer(Secret::new(typed.to_owned()))
    }

    fn start() -> Request {
        Request::Start {
            session: "vde".to_owned(),
        }
    }

    #[test]
    fn the_right_password_starts_the_session_of_who_typed_it() {
        let mut login = login();

        login.told(begin());

        assert_eq!(login.told(answer("right")), Reply::Granted);
        assert_eq!(login.told(start()), Reply::Starting);
        assert_eq!(login.launcher.0, [("ada".to_owned(), "vde".to_owned())]);
    }

    #[test]
    fn no_session_starts_before_a_password_was_granted() {
        let ways_there: [&[Request]; 5] = [
            &[],
            &[begin()],
            &[begin(), answer("wrong")],
            &[begin(), answer("right"), Request::Cancel],
            &[begin(), answer("right"), begin()],
        ];

        for way in ways_there {
            let mut login = login();

            for request in way {
                login.told(request.clone());
            }

            assert_eq!(login.told(start()), Reply::OutOfTurn, "{way:?}");
            assert!(login.launcher.0.is_empty(), "{way:?}");
        }
    }

    #[test]
    fn one_grant_starts_one_session() {
        let mut login = login();

        for request in [begin(), answer("right"), start()] {
            login.told(request);
        }

        assert_eq!(login.told(start()), Reply::OutOfTurn);
        assert_eq!(login.launcher.0.len(), 1);
    }
}
