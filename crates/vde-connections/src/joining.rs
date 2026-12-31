use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use vde_core::Secret;
use vde_status::{Domain, EapWay, Joining, Login, Nearby, Protection, Server};
use vde_toolkit::{
    Button, Choice, Element, Password, Quick, SecretTyping, Setting, Tone, Typing,
    widgets::Icon,
};
use vde_words::common;

use crate::{network::Asked, words};

const LONGEST_NAME: usize = 32;
const SHORTEST_PASSWORD: usize = 8;
const LONGEST_PASSWORD: usize = 63;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Open,
    #[default]
    Password,
    Account,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WayIn {
    #[default]
    Peap,
    TtlsPap,
    TtlsMschapv2,
    Certificate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Identity,
    Domain,
    Anonymous,
    Authority,
    Certificate,
    Key,
}

#[derive(Clone, Debug)]
pub enum Told {
    Kind(Kind),
    WayIn(WayIn),
    Typed(Field, String),
    Password(Secret),
    KeyPassword(Secret),
    ShowThePassword,
    ShowMore(bool),
    OwnAuthority(bool),
    Unchecked(bool),
}

#[derive(Clone, Debug, Default)]
pub struct Form {
    pub seen: Option<Box<Nearby>>,
    pub kind: Kind,
    pub way: WayIn,
    name: String,
    identity: String,
    password: Secret,
    domain: String,
    is_domain_typed: bool,
    anonymous: String,
    authority: String,
    certificate: String,
    key: String,
    key_password: Secret,
    has_an_own_authority: bool,
    is_unchecked: bool,
    shows_more: bool,
    shows_the_password: bool,
    pub is_joining: bool,
    pub failed: Option<String>,
}

impl Form {
    pub fn hidden() -> Self {
        Self::default()
    }

    pub fn of(seen: Nearby) -> Self {
        Self {
            seen: Some(Box::new(seen)),
            kind: Kind::Account,
            ..Self::default()
        }
    }

    pub fn name(&self) -> &str {
        self.seen.as_ref().map_or(&self.name, |seen| &seen.name)
    }

    pub fn take(&mut self, told: Told) {
        match told {
            Told::Kind(kind) => self.kind = kind,
            Told::WayIn(way) => self.way = way,
            Told::Typed(field, text) => self.typed(field, text),
            Told::Password(password) => self.password = password,
            Told::KeyPassword(password) => self.key_password = password,
            Told::ShowThePassword => self.shows_the_password = !self.shows_the_password,
            Told::ShowMore(shows) => self.shows_more = shows,
            Told::OwnAuthority(has_one) => self.has_an_own_authority = has_one,
            Told::Unchecked(is_unchecked) => self.is_unchecked = is_unchecked,
        }

        self.failed = None;
    }

    pub fn choose(&mut self, field: Field, path: &Path) {
        self.typed(field, path.to_string_lossy().into_owned());
    }

    pub fn forget_the_secrets(&mut self) {
        self.password.clear();
        self.key_password.clear();
        self.shows_the_password = false;
    }

    fn typed(&mut self, field: Field, text: String) {
        match field {
            Field::Name => self.name = text,

            Field::Identity => {
                if !self.is_domain_typed {
                    self.domain = Domain::of_the_account(&text)
                        .map(|domain| domain.name().to_owned())
                        .unwrap_or_default();
                }

                self.identity = text;
            }

            Field::Domain => {
                self.is_domain_typed = !text.is_empty();
                self.domain = text;
            }

            Field::Anonymous => self.anonymous = text,
            Field::Authority => self.authority = text,
            Field::Certificate => self.certificate = text,
            Field::Key => self.key = text,
        }
    }

    pub fn trouble(&self, field: Field) -> Option<&'static str> {
        match field {
            Field::Name => (self.name.len() > LONGEST_NAME).then(words::name_too_long),

            Field::Domain => (!self.domain.is_empty()
                && Domain::of_a_server(&self.domain).is_none())
            .then(words::not_a_domain),

            Field::Authority => not_a_whole_path(&self.authority),
            Field::Certificate => not_a_whole_path(&self.certificate),
            Field::Key => not_a_whole_path(&self.key),
            Field::Identity | Field::Anonymous => None,
        }
    }

    fn password_trouble(&self) -> Option<&'static str> {
        let typed = self.password.reveal();
        let is_a_key = typed.len() == 64 && typed.bytes().all(|byte| byte.is_ascii_hexdigit());

        (typed.len() > LONGEST_PASSWORD && !is_a_key).then(words::password_too_long)
    }

    fn server(&self) -> Option<Server> {
        if self.is_unchecked {
            return Some(Server::Unchecked);
        }

        if !self.has_an_own_authority {
            return Domain::of_a_server(&self.domain).map(Server::System);
        }

        let domain = match self.domain.trim() {
            "" => None,
            typed => Some(Domain::of_a_server(typed)?),
        };

        Some(Server::Own {
            authority: a_whole_path(&self.authority)?,
            domain,
        })
    }

    fn login(&self) -> Option<Login> {
        let identity = self.identity.trim();
        let password = || (!self.password.is_empty()).then(|| self.password.clone());
        let way = match self.way {
            WayIn::Peap => EapWay::Peap(password()?),
            WayIn::TtlsPap => EapWay::TtlsPap(password()?),
            WayIn::TtlsMschapv2 => EapWay::TtlsMschapv2(password()?),
            WayIn::Certificate => EapWay::Certificate {
                certificate: a_whole_path(&self.certificate)?,
                key: a_whole_path(&self.key)?,
                key_password: self.key_password.clone(),
            },
        };

        Some(Login {
            identity: (!identity.is_empty()).then(|| identity.to_owned())?,
            anonymous: self.anonymous.trim().to_owned(),
            way,
            server: self.server()?,
        })
    }

    pub fn joining(&self) -> Option<Joining> {
        let name = self.name();

        if name.is_empty() || (self.seen.is_none() && name.len() > LONGEST_NAME) {
            return None;
        }

        let protection = match self.kind {
            Kind::Open => Protection::Open,

            Kind::Password => {
                let long_enough = self.password.len() >= SHORTEST_PASSWORD;

                (long_enough && self.password_trouble().is_none())
                    .then(|| Protection::Password(self.password.clone()))?
            }

            Kind::Account => Protection::Account(Box::new(self.login()?)),
        };

        Some(Joining {
            name: name.to_owned(),
            seen: self.seen.clone(),
            protection,
        })
    }

    pub fn view<M: Clone + From<Asked> + 'static>(&self, is_full: bool) -> Element<M> {
        let mut parts = Vec::new();

        if self.seen.is_none() {
            let protections = [
                (common::none(), Kind::Open),
                (words::password(), Kind::Password),
                (words::account(), Kind::Account),
            ];

            self.field(&mut parts, words::network_name(), Field::Name, true);
            parts.push(Element::label(words::protection()));
            parts.push(switcher(&protections, self.kind, Told::Kind));
        }

        match self.kind {
            Kind::Open => {}
            Kind::Password => self.secret(&mut parts, words::password(), is_full, true),
            Kind::Account => self.account(&mut parts, is_full),
        }

        if let Some(why) = &self.failed {
            parts.push(Element::prose(why, Tone::Danger));
        }

        let connect = Element::Button(Button {
            text: if self.is_joining {
                words::connecting().to_owned()
            } else {
                common::connect().to_owned()
            },
            icon: None,
            is_main: true,
            means: self.can_join().then(|| M::from(Asked::Submit)),
        });

        parts.push(Element::answers(vec![
            Element::button(common::not_now(), M::from(Asked::NotNow)),
            connect,
        ]));

        Element::close(parts)
    }

    fn can_join(&self) -> bool {
        !self.is_joining && self.joining().is_some()
    }

    fn account<M: Clone + From<Asked> + 'static>(
        &self,
        parts: &mut Vec<Element<M>>,
        is_full: bool,
    ) {
        let takes_a_certificate = self.way == WayIn::Certificate;

        self.field(
            parts,
            words::account_name(),
            Field::Identity,
            self.seen.is_some(),
        );

        if takes_a_certificate {
            self.path(parts, words::certificate_of_yours(), Field::Certificate);
            self.path(parts, words::key_of_yours(), Field::Key);
            self.secret(parts, words::key_password(), is_full, false);
        } else {
            self.secret(parts, words::password(), is_full, false);
        }

        if !self.is_unchecked {
            if is_full {
                let by = [
                    (words::by_the_system(), false),
                    (words::by_a_file(), true),
                ];

                parts.push(Element::label(words::check_the_server()));
                parts.push(switcher(&by, self.has_an_own_authority, Told::OwnAuthority));

                if self.has_an_own_authority {
                    self.path(parts, words::authority_file(), Field::Authority);
                }
            }

            self.field(parts, words::server_domain(), Field::Domain, false);
            parts.push(Element::prose(words::server_domain_hint(), Tone::Faint));
        }

        if !is_full {
            return;
        }

        parts.push(Element::Rows(vec![Element::setting(
            words::more(),
            "",
            Setting::Folds {
                is_open: self.shows_more,
                turned: told(Told::ShowMore(!self.shows_more)),
            },
            None,
        )]));

        if self.shows_more {
            self.more(parts);
        }

        if self.is_unchecked {
            parts.push(Element::prose(words::unchecked_warning(), Tone::Danger));
        }
    }

    fn more<M: Clone + From<Asked> + 'static>(&self, parts: &mut Vec<Element<M>>) {
        let ways = [
            ("PEAP", WayIn::Peap),
            ("TTLS · PAP", WayIn::TtlsPap),
            ("TTLS · MSCHAPv2", WayIn::TtlsMschapv2),
            ("TLS", WayIn::Certificate),
        ];

        parts.push(Element::label(words::way_in()));
        parts.push(switcher(&ways, self.way, Told::WayIn));
        self.field(parts, words::anonymous_name(), Field::Anonymous, false);
        parts.push(Element::Rows(vec![Element::setting(
            words::do_not_check(),
            words::unchecked_warning(),
            Setting::Switch {
                is_on: self.is_unchecked,
                turned: told(Told::Unchecked(!self.is_unchecked)),
            },
            None,
        )]));
    }

    fn typing<M: Clone + From<Asked> + 'static>(
        &self,
        field: Field,
        takes_the_keys: bool,
    ) -> Typing<M> {
        let (key, text) = match field {
            Field::Name => ("join name", &self.name),
            Field::Identity => ("join identity", &self.identity),
            Field::Domain => ("join domain", &self.domain),
            Field::Anonymous => ("join anonymous name", &self.anonymous),
            Field::Authority => ("join authority", &self.authority),
            Field::Certificate => ("join certificate", &self.certificate),
            Field::Key => ("join key", &self.key),
        };

        Typing {
            key: key.to_owned(),
            text: text.clone(),
            unless_typed: String::new(),
            icon: None,
            takes_the_keys,
            is_wide: true,
            selects: None,
            typed: Rc::new(move |text| told(Told::Typed(field, text))),
            entered: self.can_join().then(|| M::from(Asked::Submit)),
        }
    }

    fn field<M: Clone + From<Asked> + 'static>(
        &self,
        parts: &mut Vec<Element<M>>,
        name: &str,
        field: Field,
        takes_the_keys: bool,
    ) {
        parts.push(Element::label(name));
        parts.push(Element::Typing(self.typing(field, takes_the_keys)));

        if let Some(trouble) = self.trouble(field) {
            parts.push(Element::prose(trouble, Tone::Danger));
        }
    }

    fn path<M: Clone + From<Asked> + 'static>(
        &self,
        parts: &mut Vec<Element<M>>,
        name: &str,
        field: Field,
    ) {
        let choose = Element::button(
            words::choose_a_file(),
            M::from(Asked::Choose(field)),
        );

        parts.push(Element::label(name));
        parts.push(Element::row(vec![
            Element::Typing(self.typing(field, false)),
            choose,
        ]));

        if let Some(trouble) = self.trouble(field) {
            parts.push(Element::prose(trouble, Tone::Danger));
        }
    }

    fn secret<M: Clone + From<Asked> + 'static>(
        &self,
        parts: &mut Vec<Element<M>>,
        name: &str,
        is_full: bool,
        takes_the_keys: bool,
    ) {
        let is_of_the_key = self.kind == Kind::Account && self.way == WayIn::Certificate;
        let (key, text, typed): (_, _, fn(Secret) -> Told) = if is_of_the_key {
            ("join key password", &self.key_password, Told::KeyPassword)
        } else {
            ("join password", &self.password, Told::Password)
        };
        let typing = SecretTyping {
            key: key.to_owned(),
            text: text.clone(),
            unless_typed: String::new(),
            icon: Some(Icon::Lock),
            takes_the_keys,
            is_wide: true,
            is_hidden: !self.shows_the_password,
            typed: Rc::new(move |secret| self::told(typed(secret))),
            entered: self.can_join().then(|| M::from(Asked::Submit)),
        };

        parts.push(Element::label(name));

        if is_full {
            parts.push(Element::Secret(typing));
        } else {
            parts.push(
                Quick::Password(Password {
                    typing,
                    is_wrong: self.failed.is_some(),
                    show: told(Told::ShowThePassword),
                })
                .into(),
            );
        }

        if !is_of_the_key && let Some(trouble) = self.password_trouble() {
            parts.push(Element::prose(trouble, Tone::Danger));
        }
    }
}

fn told<M: From<Asked>>(told: Told) -> M {
    M::from(Asked::Told(told))
}

fn switcher<M: Clone + From<Asked> + 'static, T: Copy + PartialEq>(
    options: &[(&str, T)],
    chosen: T,
    means: fn(T) -> Told,
) -> Element<M> {
    let choices = options
        .iter()
        .map(|(text, value)| Choice {
            text: (*text).to_owned(),
            tone: Tone::Plain,
            means: told(means(*value)),
        })
        .collect();
    let chosen = options.iter().position(|(_, value)| *value == chosen);

    Element::Switcher(choices, chosen)
}

fn a_whole_path(typed: &str) -> Option<PathBuf> {
    let path = Path::new(typed.trim());

    path.is_absolute().then(|| path.to_path_buf())
}

fn not_a_whole_path(typed: &str) -> Option<&'static str> {
    (!typed.is_empty() && a_whole_path(typed).is_none()).then(words::not_a_whole_path)
}

#[cfg(test)]
mod tests {
    use vde_core::Secret;
    use vde_status::{Domain, EapWay, Lock, Nearby, Protection, Server};

    use super::{Field, Form, Kind, Told, WayIn};

    fn typed(form: &mut Form, field: Field, text: &str) {
        form.take(Told::Typed(field, text.to_owned()));
    }

    fn password(form: &mut Form, text: &str) {
        form.take(Told::Password(Secret::of(text)));
    }

    fn account() -> Form {
        let mut form = Form::of(Nearby::unknown("eduroam", 80, Lock::Account));

        typed(&mut form, Field::Identity, "person@example.edu");
        password(&mut form, "secret");
        form
    }

    fn server(form: &Form) -> Server {
        match form.joining().unwrap().protection {
            Protection::Account(login) => login.server,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_domain_after_the_at_is_proposed_until_one_is_typed() {
        let mut form = account();

        assert_eq!(form.domain, "example.edu");
        typed(&mut form, Field::Identity, "person@other.edu");
        assert_eq!(form.domain, "other.edu");
        typed(&mut form, Field::Domain, "radius.other.edu");
        typed(&mut form, Field::Identity, "person@third.edu");
        assert_eq!(form.domain, "radius.other.edu");
        typed(&mut form, Field::Domain, "");
        typed(&mut form, Field::Identity, "person@fourth.edu");
        assert_eq!(form.domain, "fourth.edu");
    }

    #[test]
    fn an_account_cannot_be_joined_without_a_check_unless_that_was_switched_on() {
        let mut form = account();

        assert_eq!(
            server(&form),
            Server::System(Domain::of_a_server("example.edu").unwrap())
        );

        typed(&mut form, Field::Domain, "");
        assert!(form.joining().is_none());
        typed(&mut form, Field::Identity, "person");
        assert!(form.joining().is_none());
        typed(&mut form, Field::Domain, "edu");
        assert!(form.joining().is_none());
        assert!(form.trouble(Field::Domain).is_some());

        form.take(Told::OwnAuthority(true));
        assert!(form.joining().is_none());
        typed(&mut form, Field::Authority, "eduroam.pem");
        typed(&mut form, Field::Domain, "");
        assert!(form.joining().is_none());
        assert!(form.trouble(Field::Authority).is_some());
        typed(&mut form, Field::Authority, "/home/x/eduroam.pem");
        assert!(matches!(server(&form), Server::Own { domain: None, .. }));

        form.take(Told::OwnAuthority(false));
        assert!(form.joining().is_none());
        form.take(Told::Unchecked(true));
        assert_eq!(server(&form), Server::Unchecked);
        form.take(Told::Unchecked(false));
        assert!(form.joining().is_none());
    }

    #[test]
    fn a_certificate_of_the_person_needs_both_files_and_no_password() {
        let mut form = account();

        form.take(Told::WayIn(WayIn::Certificate));
        password(&mut form, "");
        assert!(form.joining().is_none());
        typed(&mut form, Field::Certificate, "/c.pem");
        typed(&mut form, Field::Key, "/k.pem");

        let Protection::Account(login) = form.joining().unwrap().protection else {
            panic!("an account");
        };

        assert!(matches!(
            login.way,
            EapWay::Certificate { ref key_password, .. } if key_password.is_empty()
        ));
    }

    #[test]
    fn a_hidden_network_needs_a_name_and_a_password_that_fits() {
        let mut form = Form::hidden();

        assert!(form.joining().is_none());
        typed(&mut form, Field::Name, "Cellar");
        assert!(form.joining().is_none());
        password(&mut form, "seven77");
        assert!(form.joining().is_none());
        password(&mut form, "eight888");
        assert!(form.joining().is_some());
        password(&mut form, &"x".repeat(64));
        assert!(form.joining().is_none());
        assert!(form.password_trouble().is_some());
        password(&mut form, &"a".repeat(64));
        assert!(form.joining().is_some());

        typed(&mut form, Field::Name, &"n".repeat(33));
        assert!(form.joining().is_none());
        assert!(form.trouble(Field::Name).is_some());

        typed(&mut form, Field::Name, "Cellar");
        form.take(Told::Kind(Kind::Open));

        let joining = form.joining().unwrap();

        assert_eq!(joining.protection, Protection::Open);
        assert!(joining.seen.is_none());
    }

    #[test]
    fn nothing_that_is_shown_of_the_form_says_a_secret_and_they_are_forgotten() {
        let mut form = account();

        form.take(Told::KeyPassword(Secret::of("hunter2")));
        password(&mut form, "hunter2");

        assert!(!format!("{form:?}").contains("hunter2"));
        assert!(!format!("{:?}", Told::Password(Secret::of("hunter2"))).contains("hunter2"));

        form.forget_the_secrets();

        assert!(form.password.is_empty() && form.key_password.is_empty());
    }
}
