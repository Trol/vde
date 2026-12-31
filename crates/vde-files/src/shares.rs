use std::{
    env,
    path::{Path, PathBuf},
    thread,
};

use vde_core::Secret;
use vde_shares::{
    Address, Error, Joined, Keyring, KeyringError, Knocked, Login, Neighbour, Neighbours, Place,
    Share, knocked, shares_of, try_the_door,
};
use vde_toolkit::{Desk, Post};
use vde_work::{ToJoin, Trouble};

use crate::{
    files::{Files, Message, told},
    view, words,
};

#[derive(Clone, Debug)]
pub enum Net {
    Around(Vec<Neighbour>),
    Joined(Vec<Joined>),
    Connect,
    Visit(Address),
    Typed(Field, String),
    Password(Secret),
    Remember(bool),
    GoOn,
    Remembered(u64, Login, bool),
    NotKept(String),
    Listed(u64, Result<Vec<Share>, Shut>),
    Open(String),
    IsLetIn(u64, Result<(), Shut>),
    IsJoined(u64, Result<PathBuf, Trouble>),
    LetGo(PathBuf),
    IsLetGo(Result<PathBuf, Trouble>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Address,
    Name,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shut {
    pub told: String,
    pub wants_a_login: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Address,
    Asking,
    Login,
    Shares(Vec<Share>),
    Joining,
}

#[derive(Clone, Debug)]
pub struct Visit {
    pub typed: String,
    pub address: Option<Address>,
    pub login: Login,
    pub stage: Stage,
    pub trouble: Option<String>,
    pub remembers: bool,
    has_signed_in: bool,
    kept_was_wrong: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct KeyringAt(pub fn() -> Result<Keyring, KeyringError>);

#[derive(Debug, Default)]
pub struct Shares {
    pub around: Vec<Neighbour>,
    pub joined: Vec<Joined>,
    pub visit: Option<Visit>,
    pub keyring: KeyringAt,
    number: u64,
}

impl Default for KeyringAt {
    fn default() -> Self {
        Self(Keyring::here)
    }
}

impl From<Error> for Shut {
    fn from(error: Error) -> Self {
        Self {
            told: told(&error),
            wants_a_login: matches!(error, Error::WantsALogin { .. }),
        }
    }
}

impl Visit {
    pub fn can_go_on(&self) -> bool {
        match self.stage {
            Stage::Address => meant(&self.typed).is_some(),
            Stage::Login => !self.login.name.is_empty(),
            Stage::Asking | Stage::Shares(_) | Stage::Joining => false,
        }
    }

    fn login_to_try(&self) -> Login {
        let is_named = self.has_signed_in
            || !self.login.password.is_empty()
            || self
                .address
                .as_ref()
                .is_some_and(|address| address.person.is_some());

        if is_named {
            self.login.clone()
        } else {
            Login::of_a_guest()
        }
    }
}

impl Shares {
    pub fn watched(desk: &Desk<Message>) -> Self {
        let (around, joined) = (desk.post(), desk.post());

        Neighbours::watched(move |all| around.send(Message::Net(Net::Around(all))));
        Joined::watched(move |all| joined.send(Message::Net(Net::Joined(all))));
        Self::default()
    }

    pub fn close_the_door(&mut self) {
        if self.is_at_the_door() {
            self.visit = None;
        } else if let Some(visit) = &mut self.visit {
            visit.login.password.clear();
        }
    }

    fn is_at_the_door(&self) -> bool {
        self.visit
            .as_ref()
            .is_some_and(|visit| visit.stage != Stage::Joining)
    }

    pub fn called<'a>(&'a self, host: &'a str) -> &'a str {
        self.around
            .iter()
            .find(|neighbour| neighbour.address == host)
            .map_or(host, |neighbour| &neighbour.name)
    }

    pub fn hold(&self, path: &Path) -> bool {
        self.joined
            .iter()
            .any(|joined| path.starts_with(&joined.at))
    }

    fn opened(&self, address: &Address) -> Option<PathBuf> {
        let share = address.share.as_deref()?;

        self.joined
            .iter()
            .find(|joined| {
                joined.host.eq_ignore_ascii_case(&address.host)
                    && joined.share.eq_ignore_ascii_case(share)
            })
            .map(|joined| joined.at.join(&address.below))
    }
}

impl Files {
    pub fn go_about_the_net(&mut self, net: Net, desk: &mut Desk<Message>) {
        match net {
            Net::Around(around) => self.shares.around = around,
            Net::Joined(joined) => self.shares.joined = joined,

            Net::Connect => {
                self.shares.visit = Some(Visit {
                    typed: String::new(),
                    address: None,
                    login: Login::default(),
                    stage: Stage::Address,
                    trouble: None,
                    remembers: false,
                    has_signed_in: false,
                    kept_was_wrong: false,
                });
                desk.raise(view::VISITING);
            }

            Net::Visit(address) => self.visit(address, desk),

            Net::Typed(field, text) => {
                if let Some(visit) = &mut self.shares.visit {
                    match field {
                        Field::Address => visit.typed = text,
                        Field::Name => visit.login.name = text,
                    }
                }
            }

            Net::Password(password) => {
                if let Some(visit) = &mut self.shares.visit {
                    visit.login.password = password;
                }
            }

            Net::Remember(remembers) => {
                if let Some(visit) = &mut self.shares.visit {
                    visit.remembers = remembers;
                }

                desk.give_the_keys_to_a_field(view::SHARE_PASSWORD);
            }

            Net::Remembered(number, login, was_wrong) => {
                if let Some(visit) = &mut self.shares.visit
                    && number == self.shares.number
                {
                    visit.login = login;
                    visit.has_signed_in = true;
                    visit.kept_was_wrong = was_wrong;
                }
            }

            Net::NotKept(why) => desk.say(words::share_not_kept(why)),

            Net::GoOn => {
                let visit = self.shares.visit.as_ref().filter(|visit| visit.can_go_on());

                match visit.map(|visit| (&visit.stage, meant(&visit.typed))) {
                    Some((Stage::Address, Some(address))) => self.visit(address, desk),
                    Some((Stage::Login, _)) => self.sign_in(desk),
                    _ => {}
                }
            }

            Net::Open(share) => {
                if let Some(address) = self
                    .shares
                    .visit
                    .as_mut()
                    .and_then(|visit| visit.address.as_mut())
                {
                    address.share = Some(share);

                    let address = address.clone();

                    match self.shares.opened(&address) {
                        Some(path) => self.arrive(path, desk),
                        None => self.knock(desk),
                    }
                }
            }

            Net::Listed(number, listed) if number == self.shares.number => match listed {
                Ok(shares) => {
                    self.keep_the_password(desk);
                    self.reach(Stage::Shares(shares), None);
                }
                Err(shut) => self.be_shut_out(shut),
            },

            Net::IsLetIn(number, let_in) if number == self.shares.number => match let_in {
                Ok(()) => {
                    self.keep_the_password(desk);
                    self.join(desk);
                }
                Err(shut) => self.be_shut_out(shut),
            },

            Net::IsJoined(number, joined) if number == self.shares.number => {
                let below = self
                    .shares
                    .visit
                    .as_ref()
                    .and_then(|visit| visit.address.as_ref())
                    .map(|address| address.below.clone())
                    .unwrap_or_default();

                self.shares.visit = None;

                match joined {
                    Ok(at) => self.go(at.join(below), desk),
                    Err(trouble) => desk.say(trouble.told),
                }
            }

            Net::Listed(..) | Net::IsLetIn(..) | Net::IsJoined(..) => {}

            Net::LetGo(at) => {
                let post = desk.post();

                self.leave_what_is_below(&at, desk);
                thread::spawn(move || {
                    post.send(Message::Net(Net::IsLetGo(vde_work::part_with(at))))
                });
            }

            Net::IsLetGo(Ok(at)) => desk.say(words::share_let_go(vde_work::name_of(&at))),
            Net::IsLetGo(Err(trouble)) => desk.say(trouble.told),
        }
    }

    fn visit(&mut self, address: Address, desk: &mut Desk<Message>) {
        if let Some(path) = self.shares.opened(&address) {
            self.arrive(path, desk);
            return;
        }

        let name = address
            .person
            .clone()
            .or_else(|| env::var("USER").ok())
            .unwrap_or_default();

        if !self.shares.is_at_the_door() {
            desk.raise(view::VISITING);
        }

        self.shares.visit = Some(Visit {
            typed: address.to_string(),
            address: Some(address),
            login: Login {
                name,
                password: Secret::default(),
            },
            stage: Stage::Address,
            trouble: None,
            remembers: false,
            has_signed_in: false,
            kept_was_wrong: false,
        });
        self.knock(desk);
    }

    fn sign_in(&mut self, desk: &Desk<Message>) {
        if let Some(visit) = &mut self.shares.visit {
            visit.has_signed_in = true;
        }

        self.knock(desk);
    }

    fn arrive(&mut self, path: PathBuf, desk: &mut Desk<Message>) {
        self.shares.visit = None;
        desk.leave_the_leaf();
        self.go(path, desk);
    }

    fn knock(&mut self, desk: &Desk<Message>) {
        self.shares.number += 1;

        let number = self.shares.number;
        let keyring = self.shares.keyring;
        let Some(visit) = &mut self.shares.visit else {
            return;
        };
        let Some(address) = visit.address.clone() else {
            return;
        };
        let (login, post) = (visit.login_to_try(), desk.post());
        let is_typed = visit.has_signed_in || !visit.login.password.is_empty();

        visit.stage = Stage::Asking;
        visit.trouble = None;
        visit.kept_was_wrong = false;
        thread::spawn(move || {
            let place = place_of(&address);
            let answer = match &address.share {
                None => {
                    let listed = knocked(&place, &login, is_typed, keyring.0, |login| {
                        shares_of(&address.host, login)
                    });

                    told_of_the_kept(&post, number, listed)
                        .map(|listed| Net::Listed(number, listed))
                }

                Some(share) => {
                    let let_in = knocked(&place, &login, is_typed, keyring.0, |login| {
                        try_the_door(&address.host, share, login)
                    });

                    told_of_the_kept(&post, number, let_in)
                        .map(|let_in| Net::IsLetIn(number, let_in))
                }
            };

            drop(login);

            if let Some(answer) = answer {
                post.send(Message::Net(answer));
            }
        });
    }

    fn keep_the_password(&mut self, desk: &Desk<Message>) {
        let keyring = self.shares.keyring;
        let Some(visit) = &mut self.shares.visit else {
            return;
        };
        let Some(address) = &visit.address else {
            return;
        };

        if !visit.remembers || !visit.has_signed_in || visit.login.password.is_empty() {
            return;
        }

        let (place, login) = (place_of(address), visit.login.clone());
        let post = desk.post();

        visit.remembers = false;
        thread::spawn(move || {
            let kept = keyring.0().and_then(|keyring| keyring.remember(&place, &login));

            if let Err(error) = kept {
                post.send(Message::Net(Net::NotKept(told(&error))));
            }
        });
    }

    fn join(&mut self, desk: &mut Desk<Message>) {
        let number = self.shares.number;
        let Some(visit) = &mut self.shares.visit else {
            return;
        };
        let Some((host, share)) = visit
            .address
            .clone()
            .and_then(|address| Some((address.host, address.share?)))
        else {
            return;
        };
        let login = visit.login_to_try();

        visit.login.password.clear();

        let (domain, name) = login.domain_and_name();

        let (domain, name) = (domain.to_owned(), name.to_owned());

        let to_join = ToJoin {
            host,
            share,
            domain,
            name,
            password: login.password,
            group: rustix::process::getgid().as_raw(),
        };
        let post = desk.post();

        visit.stage = Stage::Joining;
        desk.leave_the_leaf();
        thread::spawn(move || {
            post.send(Message::Net(Net::IsJoined(number, vde_work::join(to_join))))
        });
    }

    fn reach(&mut self, stage: Stage, trouble: Option<String>) {
        if let Some(visit) = &mut self.shares.visit {
            visit.stage = stage;
            visit.trouble = trouble;
        }
    }

    fn be_shut_out(&mut self, shut: Shut) {
        let (has_tried, kept_was_wrong) =
            self.shares.visit.as_mut().map_or((false, false), |visit| {
                let had = visit.has_signed_in || !visit.login.password.is_empty();

                visit.login.password.clear();
                (had, visit.kept_was_wrong)
            });

        if !shut.wants_a_login {
            self.reach(Stage::Address, Some(shut.told));
        } else if kept_was_wrong {
            self.reach(Stage::Login, Some(words::share_kept_wrong().to_owned()));
        } else if has_tried {
            self.reach(Stage::Login, Some(words::share_wrong_login().to_owned()));
        } else {
            self.reach(Stage::Login, None);
        }
    }
}

fn place_of(address: &Address) -> Place {
    Place {
        host: address.host.clone(),
        share: address.share.clone(),
        person: address.person.clone(),
    }
}

fn told_of_the_kept<T>(
    post: &Post<Message>,
    number: u64,
    knocked: Knocked<T>,
) -> Option<Result<T, Shut>> {
    if let Some(login) = knocked.remembered {
        post.send(Message::Net(Net::Remembered(
            number,
            login,
            knocked.was_wrong,
        )))
        .then_some(())?;
    }

    Some(knocked.answer.map_err(Shut::from))
}

pub fn meant(typed: &str) -> Option<Address> {
    let typed = typed.trim();

    Address::read(typed).or_else(|| {
        (!typed.contains("://") && !typed.starts_with(['/', '~', '.']))
            .then(|| Address::read(&format!("smb://{typed}")))
            .flatten()
    })
}

pub fn is_let_go_here(joined: &Joined) -> bool {
    vde_work::is_a_joined_share(Path::new(&joined.at))
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, time::Duration};

    use vde_core::Secret;
    use vde_shares::{Address, Joined, Keyring, KeyringError, Login, Share};
    use vde_toolkit::{App, Desk, Keys};

    use super::{Field, KeyringAt, Net, Shut, Stage, Visit, meant};
    use crate::{
        doing::Deed,
        files::{Files, Message},
        view,
    };

    fn at_the_door(files: &Files) -> &Visit {
        files.shares.visit.as_ref().unwrap()
    }

    fn a_visit(stage: Stage) -> (Files, Desk<Message>) {
        let mut files = Files::new(PathBuf::from("/"));
        let mut desk = Desk::default();

        files.update(Message::Net(Net::Connect), &mut desk);

        let visit = files.shares.visit.as_mut().unwrap();

        visit.address = Some(Address::of_a_host("127.0.0.77"));
        visit.stage = stage;
        (files, desk)
    }

    #[test]
    fn a_share_can_be_named_without_saying_how_it_is_reached() {
        assert_eq!(meant(" nas/music "), Address::read("smb://nas/music"));
        assert_eq!(meant(r"\\nas\music"), Address::read("smb://nas/music"));

        for typed in ["", "/home", "~/a", "http://nas", "./a"] {
            assert_eq!(meant(typed), None, "{typed}");
        }
    }

    #[test]
    fn who_one_is_gets_asked_only_when_a_host_wants_to_know() {
        let (mut files, mut desk) = a_visit(Stage::Asking);
        let shut = |wants_a_login| {
            Message::Net(Net::Listed(
                0,
                Err(Shut {
                    told: "it did not answer".to_owned(),
                    wants_a_login,
                }),
            ))
        };

        files.update(shut(true), &mut desk);

        assert_eq!(at_the_door(&files).stage, Stage::Login);
        assert_eq!(at_the_door(&files).trouble, None);

        files.update(Message::Net(Net::Password(Secret::of("wrong"))), &mut desk);
        files.update(shut(true), &mut desk);

        assert!(at_the_door(&files).trouble.is_some());
        assert!(at_the_door(&files).login.password.is_empty());

        files.update(shut(false), &mut desk);

        assert_eq!(at_the_door(&files).stage, Stage::Address);
        assert_eq!(
            at_the_door(&files).trouble.as_deref(),
            Some("it did not answer")
        );
    }

    #[test]
    fn debug_of_share_messages_and_state_says_nothing_of_the_password() {
        let (mut files, mut desk) = a_visit(Stage::Login);
        let short = Net::Password(Secret::of("a"));
        let long = Net::Password(Secret::of("hunter2-very-long-password"));

        assert_eq!(format!("{short:?}"), format!("{long:?}"));
        assert!(!format!("{long:?}").contains("hunter2"));

        files.update(Message::Net(short), &mut desk);

        let with_short = format!("{:?}", files.shares);

        files.update(Message::Net(long), &mut desk);

        let with_long = format!("{:?}", files.shares);

        assert_eq!(with_short, with_long);
        assert!(!with_long.contains("hunter2"));
    }

    #[test]
    fn a_share_password_is_cleared_on_cancel_closing_the_leaf_and_joining() {
        let (mut files, mut desk) = a_visit(Stage::Login);

        files.update(
            Message::Net(Net::Password(Secret::of("cancelled"))),
            &mut desk,
        );
        files.update(Message::Do(Deed::NotNow), &mut desk);

        assert!(files.shares.visit.is_none());

        let (mut files, mut desk) = a_visit(Stage::Login);

        files.update(Message::Net(Net::Password(Secret::of("closed"))), &mut desk);
        files.leaf_turned(view::VISITING, false, &mut desk);

        assert!(files.shares.visit.is_none());

        let (mut files, mut desk) = a_visit(Stage::Login);

        at_the_door(&files);
        files.shares.visit.as_mut().unwrap().address = Address::read("smb://127.0.0.77/music");
        files.update(Message::Net(Net::Password(Secret::of("right"))), &mut desk);
        files.update(
            Message::Net(Net::IsJoined(0, Ok(PathBuf::from("/usr")))),
            &mut desk,
        );

        assert!(files.shares.visit.is_none());
    }

    #[test]
    fn a_name_said_without_a_password_is_tried_as_it_is_and_not_as_a_guest() {
        let mut files = Files::new(PathBuf::from("/"));
        let mut desk = Desk::default();
        let tried = |files: &Files| at_the_door(files).login_to_try().name;

        files.update(
            Message::Net(Net::Visit(Address::read("smb://127.0.0.77/music").unwrap())),
            &mut desk,
        );

        assert_eq!(tried(&files), "Guest");

        files.update(
            Message::Net(Net::Visit(
                Address::read("smb://media@127.0.0.77/music").unwrap(),
            )),
            &mut desk,
        );

        assert_eq!(tried(&files), "media");

        let (mut files, mut desk) = a_visit(Stage::Login);

        files.update(
            Message::Net(Net::Typed(Field::Name, "media".to_owned())),
            &mut desk,
        );
        files.update(Message::Net(Net::GoOn), &mut desk);

        assert_eq!(tried(&files), "media");
    }

    #[test]
    fn a_name_that_was_refused_without_a_password_is_said_to_be_wrong() {
        let (mut files, mut desk) = a_visit(Stage::Login);

        files.update(
            Message::Net(Net::Typed(Field::Name, "media".to_owned())),
            &mut desk,
        );
        files.update(Message::Net(Net::GoOn), &mut desk);
        files.update(
            Message::Net(Net::Listed(
                1,
                Err(Shut {
                    told: "it wants to know".to_owned(),
                    wants_a_login: true,
                }),
            )),
            &mut desk,
        );

        assert_eq!(at_the_door(&files).stage, Stage::Login);
        assert!(at_the_door(&files).trouble.is_some());
    }

    #[test]
    fn an_answer_to_what_was_asked_before_changes_nothing() {
        let (mut files, mut desk) = a_visit(Stage::Asking);
        let listed = |number| Message::Net(Net::Listed(number, Ok::<Vec<Share>, _>(Vec::new())));

        files.update(listed(7), &mut desk);

        assert_eq!(at_the_door(&files).stage, Stage::Asking);

        files.update(listed(0), &mut desk);

        assert_eq!(at_the_door(&files).stage, Stage::Shares(Vec::new()));
    }

    fn no_keyring() -> Result<Keyring, KeyringError> {
        Err(KeyringError::Dismissed)
    }

    fn let_in(files: &mut Files, desk: &mut Desk<Message>, remembers: bool) {
        files.shares.keyring = KeyringAt(no_keyring);
        files.shares.visit.as_mut().unwrap().address = Address::read("smb://127.0.0.77/music");
        files.update(
            Message::Net(Net::Typed(Field::Name, "media".to_owned())),
            desk,
        );
        files.update(Message::Net(Net::Password(Secret::of("right"))), desk);
        files.update(Message::Net(Net::Remember(remembers)), desk);
        files.update(Message::Net(Net::GoOn), desk);
        files.update(Message::Net(Net::IsLetIn(1, Ok(()))), desk);
    }

    #[test]
    fn enter_goes_on_after_it_was_ticked_as_the_password_is_typed_into_again() {
        let (mut files, mut desk) = a_visit(Stage::Login);

        files.update(Message::Net(Net::Remember(true)), &mut desk);

        assert_eq!(
            desk.wanted_keys(),
            Some(&Keys::Field(view::SHARE_PASSWORD.to_owned()))
        );
    }

    fn is_told_it_was_not_kept(desk: &mut Desk<Message>) -> bool {
        std::iter::from_fn(|| desk.next_posted(Duration::from_millis(1500)))
            .any(|message| matches!(message, Message::Net(Net::NotKept(_))))
    }

    #[test]
    fn a_password_is_kept_only_where_that_was_ticked_and_once_it_proved_right() {
        for remembers in [true, false] {
            let (mut files, mut desk) = a_visit(Stage::Login);

            let_in(&mut files, &mut desk, remembers);

            assert_eq!(is_told_it_was_not_kept(&mut desk), remembers);
        }

        let (mut files, mut desk) = a_visit(Stage::Login);

        files.shares.keyring = KeyringAt(no_keyring);
        files.update(Message::Net(Net::Remember(true)), &mut desk);
        files.update(
            Message::Net(Net::Listed(
                0,
                Err(Shut {
                    told: "it wants to know".to_owned(),
                    wants_a_login: true,
                }),
            )),
            &mut desk,
        );

        assert!(!is_told_it_was_not_kept(&mut desk));
        assert!(at_the_door(&files).remembers);
    }

    #[test]
    fn a_kept_password_that_no_longer_works_is_said_so_and_leaves_the_name() {
        let (mut files, mut desk) = a_visit(Stage::Asking);
        let kept = Login {
            name: "media".to_owned(),
            password: Secret::of("old"),
        };

        files.update(Message::Net(Net::Remembered(0, kept, true)), &mut desk);
        files.update(
            Message::Net(Net::Listed(
                0,
                Err(Shut {
                    told: "it wants to know".to_owned(),
                    wants_a_login: true,
                }),
            )),
            &mut desk,
        );

        let visit = at_the_door(&files);

        assert_eq!(visit.stage, Stage::Login);
        assert_eq!(visit.login.name, "media");
        assert!(visit.login.password.is_empty());
        assert_eq!(
            visit.trouble.as_deref(),
            Some("The password that was kept no longer works")
        );
    }

    #[test]
    fn a_share_that_is_open_already_is_gone_to_without_asking() {
        let (mut files, mut desk) = a_visit(Stage::Shares(Vec::new()));

        files.shares.joined = vec![Joined {
            host: "127.0.0.77".to_owned(),
            share: "Music".to_owned(),
            at: PathBuf::from("/usr"),
        }];
        files.update(Message::Net(Net::Open("music".to_owned())), &mut desk);

        assert!(files.shares.visit.is_none());
        assert_eq!(
            files.shown().asked.as_ref().map(|asked| asked.path.clone()),
            Some(PathBuf::from("/usr"))
        );
    }
}
