use std::path::PathBuf;

use vde_core::Secret;
use zbus::{Connection, MatchRule, OwnedObjectPath, Proxy, block_on, message::Type};

use crate::{
    said::{Said, taken},
    served::{Asks, NotDone, Served, Told, answered, called, served},
};

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const NAME: &str = "org.freedesktop.Accounts";
const PATH: &str = "/org/freedesktop/Accounts";
const PERSON: &str = "org.freedesktop.Accounts.User";
const STANDARD: i32 = 0;
const ADMINISTRATOR: i32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub number: u32,
    pub name: String,
    pub called: String,
    pub is_administrator: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountDeed {
    Call(u32, String),
    Picture(u32, Option<PathBuf>),
    Password(u32, Secret),
    Administrator(u32, bool),
    Add {
        name: String,
        called: String,
        is_administrator: bool,
        hash: Secret,
    },
    Remove {
        number: u32,
        with_files: bool,
    },
}

struct Accounts {
    known_here: Box<dyn Fn() -> Vec<u32> + Send>,
}

impl Served for Accounts {
    type State = Vec<Account>;
    type Deed = AccountDeed;

    fn heeds(&self) -> zbus::Result<Vec<MatchRule<'static>>> {
        Ok(vec![
            MatchRule::builder()
                .msg_type(Type::Signal)
                .path_namespace(PATH)
                .build()?,
        ])
    }

    fn read(&self, connection: &Connection) -> zbus::Result<Vec<Account>> {
        block_on(read_on(connection, &(self.known_here)()))
    }

    fn does(&self, connection: &Connection, deed: &AccountDeed) -> Result<(), NotDone> {
        block_on(done_on(connection, deed))
    }
}

pub fn accounts(
    known_here: impl Fn() -> Vec<u32> + Send + 'static,
    told: impl Fn(Told<Vec<Account>, AccountDeed>) -> bool + Send + 'static,
) -> Asks<AccountDeed> {
    let service = Accounts {
        known_here: Box::new(known_here),
    };

    served(service, || block_on(Connection::system()), told)
}

async fn read_on(connection: &Connection, known_here: &[u32]) -> zbus::Result<Vec<Account>> {
    let manager = Proxy::new(connection, NAME, PATH, NAME).await?;
    let mut paths: Vec<OwnedObjectPath> = manager.call("ListCachedUsers", &()).await?;

    for &number in known_here {
        let found: zbus::Result<OwnedObjectPath> =
            manager.call("FindUserById", &(i64::from(number),)).await;

        if let Ok(path) = found
            && !paths.contains(&path)
        {
            paths.push(path);
        }
    }

    let mut all = Vec::new();

    for path in &paths {
        let properties = Proxy::new(connection, NAME, path.as_str(), PROPERTIES).await?;
        let said: zbus::Result<Said> = properties.call("GetAll", &(PERSON,)).await;
        let Ok(said) = said else {
            continue;
        };

        if taken(&said, "SystemAccount").unwrap_or_default() {
            continue;
        }

        let (Some(number), Some(name)) = (
            taken::<u64>(&said, "Uid").and_then(|number| u32::try_from(number).ok()),
            taken::<String>(&said, "UserName"),
        ) else {
            continue;
        };
        let called = taken::<String>(&said, "RealName")
            .filter(|called| !called.is_empty())
            .unwrap_or_else(|| name.clone());

        all.push(Account {
            number,
            name,
            called,
            is_administrator: taken(&said, "AccountType") == Some(ADMINISTRATOR),
        });
    }

    Ok(all)
}

async fn done_on(connection: &Connection, deed: &AccountDeed) -> Result<(), NotDone> {
    let manager = (NAME, PATH, NAME);

    match deed {
        AccountDeed::Call(number, called_so) => {
            of_the_person(connection, *number, "SetRealName", &(called_so.as_str(),)).await
        }

        AccountDeed::Picture(number, picture) => {
            let path = picture
                .as_ref()
                .map_or_else(String::new, |picture| picture.display().to_string());

            of_the_person(connection, *number, "SetIconFile", &(path,)).await
        }

        AccountDeed::Password(number, hash) => {
            of_the_person(connection, *number, "SetPassword", &(hash.reveal(), "")).await
        }

        AccountDeed::Administrator(number, is_one) => {
            let kind = kind_of(*is_one);

            of_the_person(connection, *number, "SetAccountType", &(kind,)).await
        }

        AccountDeed::Add {
            name,
            called: called_so,
            is_administrator,
            hash,
        } => {
            let kind = kind_of(*is_administrator);
            let added: Option<OwnedObjectPath> = answered(
                connection,
                manager,
                "CreateUser",
                &(name.as_str(), called_so.as_str(), kind),
            )
            .await?;
            let path = added.ok_or(NotDone::NoService)?;

            called(
                connection,
                (NAME, path.as_str(), PERSON),
                "SetPassword",
                &(hash.reveal(), ""),
            )
            .await
            .map_err(|source| NotDone::PasswordNotSet {
                name: called_so.clone(),
                source: Box::new(source),
            })
        }

        AccountDeed::Remove { number, with_files } => {
            called(
                connection,
                manager,
                "DeleteUser",
                &(i64::from(*number), *with_files),
            )
            .await
        }
    }
}

async fn of_the_person<B: serde::Serialize + zbus::zvariant::DynamicType>(
    connection: &Connection,
    number: u32,
    method: &str,
    body: &B,
) -> Result<(), NotDone> {
    let found: Option<OwnedObjectPath> = answered(
        connection,
        (NAME, PATH, NAME),
        "FindUserById",
        &(i64::from(number),),
    )
    .await?;
    let path = found.ok_or(NotDone::NoService)?;

    called(connection, (NAME, path.as_str(), PERSON), method, body).await
}

const fn kind_of(is_administrator: bool) -> i32 {
    if is_administrator {
        ADMINISTRATOR
    } else {
        STANDARD
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

    use parking_lot::Mutex;
    use vde_core::Secret;
    use zbus::{ObjectServer, OwnedObjectPath, block_on, connection::Builder, fdo, interface};

    use super::{Account, AccountDeed, PATH, done_on, read_on};
    use crate::served::{NotDone, tests::connected};

    type Calls = Arc<Mutex<Vec<String>>>;

    struct Manager {
        calls: Calls,
        people: BTreeMap<i64, bool>,
        refuses_passwords: bool,
    }

    struct Person {
        calls: Calls,
        number: u64,
        is_system: bool,
        refuses_passwords: bool,
    }

    fn path_of(number: i64) -> OwnedObjectPath {
        OwnedObjectPath::try_from(format!("{PATH}/User{number}")).unwrap()
    }

    #[interface(name = "org.freedesktop.Accounts")]
    impl Manager {
        fn list_cached_users(&self) -> Vec<OwnedObjectPath> {
            vec![path_of(1001)]
        }

        fn find_user_by_id(&self, number: i64) -> fdo::Result<OwnedObjectPath> {
            self.people
                .contains_key(&number)
                .then(|| path_of(number))
                .ok_or_else(|| fdo::Error::Failed("nobody".to_owned()))
        }

        async fn create_user(
            &self,
            name: String,
            called: String,
            kind: i32,
            #[zbus(object_server)] server: &ObjectServer,
        ) -> fdo::Result<OwnedObjectPath> {
            self.calls
                .lock()
                .push(format!("create {name} {called} {kind}"));

            let person = Person {
                calls: self.calls.clone(),
                number: 1002,
                is_system: false,
                refuses_passwords: self.refuses_passwords,
            };

            server.at(path_of(1002), person).await?;

            Ok(path_of(1002))
        }

        fn delete_user(&self, number: i64, with_files: bool) {
            self.calls
                .lock()
                .push(format!("delete {number} {with_files}"));
        }
    }

    #[interface(name = "org.freedesktop.Accounts.User")]
    impl Person {
        #[zbus(property)]
        fn uid(&self) -> u64 {
            self.number
        }

        #[zbus(property)]
        fn user_name(&self) -> String {
            format!("person{}", self.number)
        }

        #[zbus(property)]
        fn real_name(&self) -> String {
            if self.number == 1000 {
                "Some One".to_owned()
            } else {
                String::new()
            }
        }

        #[zbus(property)]
        fn account_type(&self) -> i32 {
            i32::from(self.number == 1000)
        }

        #[zbus(property)]
        fn system_account(&self) -> bool {
            self.is_system
        }

        fn set_real_name(&self, called: String) {
            self.calls
                .lock()
                .push(format!("{} called {called}", self.number));
        }

        fn set_icon_file(&self, path: String) {
            self.calls
                .lock()
                .push(format!("{} picture {path:?}", self.number));
        }

        fn set_password(&self, hash: String, hint: String) -> fdo::Result<()> {
            if self.refuses_passwords {
                return Err(fdo::Error::AccessDenied("no".to_owned()));
            }

            self.calls
                .lock()
                .push(format!("{} password {hash} {hint:?}", self.number));
            Ok(())
        }

        fn set_account_type(&self, kind: i32) {
            self.calls
                .lock()
                .push(format!("{} kind {kind}", self.number));
        }
    }

    fn serving(calls: &Calls, refuses_passwords: bool) -> (zbus::Connection, zbus::Connection) {
        let calls = calls.clone();

        connected(move |server: Builder<'_>| {
            let manager = Manager {
                calls: calls.clone(),
                people: BTreeMap::from([(1000, false), (1001, false), (999, true)]),
                refuses_passwords,
            };

            [(1000, false), (1001, false), (999, true)]
                .into_iter()
                .fold(
                    server.serve_at(PATH, manager),
                    |server, (number, is_system)| {
                        let person = Person {
                            calls: calls.clone(),
                            number,
                            is_system,
                            refuses_passwords,
                        };

                        server.serve_at(path_of(number as i64), person)
                    },
                )
        })
    }

    #[test]
    fn people_are_those_the_service_keeps_and_those_known_here_but_no_services() {
        let (client, _server) = serving(&Calls::default(), false);

        let people = block_on(read_on(&client, &[1000, 1001, 999, 4242])).unwrap();

        assert_eq!(
            people,
            [
                Account {
                    number: 1001,
                    name: "person1001".to_owned(),
                    called: "person1001".to_owned(),
                    is_administrator: false,
                },
                Account {
                    number: 1000,
                    name: "person1000".to_owned(),
                    called: "Some One".to_owned(),
                    is_administrator: true,
                },
            ]
        );
    }

    #[test]
    fn each_deed_reaches_the_person_it_is_about() {
        let calls = Calls::default();
        let (client, _server) = serving(&calls, false);

        for deed in [
            AccountDeed::Call(1000, "Another Name".to_owned()),
            AccountDeed::Picture(1000, Some(PathBuf::from("/run/face.png"))),
            AccountDeed::Picture(1000, None),
            AccountDeed::Password(1001, Secret::of("$y$hash")),
            AccountDeed::Administrator(1001, true),
            AccountDeed::Remove {
                number: 1001,
                with_files: false,
            },
            AccountDeed::Add {
                name: "new".to_owned(),
                called: "New Person".to_owned(),
                is_administrator: false,
                hash: Secret::of("$y$other"),
            },
        ] {
            block_on(done_on(&client, &deed)).unwrap();
        }

        assert_eq!(
            *calls.lock(),
            [
                "1000 called Another Name",
                "1000 picture \"/run/face.png\"",
                "1000 picture \"\"",
                "1001 password $y$hash \"\"",
                "1001 kind 1",
                "delete 1001 false",
                "create new New Person 0",
                "1002 password $y$other \"\"",
            ]
        );
    }

    #[test]
    fn an_account_added_without_its_password_is_told_as_such() {
        let calls = Calls::default();
        let (client, _server) = serving(&calls, true);
        let deed = AccountDeed::Add {
            name: "new".to_owned(),
            called: "New Person".to_owned(),
            is_administrator: true,
            hash: Secret::of("$y$hash"),
        };

        let outcome = block_on(done_on(&client, &deed));

        assert!(matches!(
            outcome,
            Err(NotDone::PasswordNotSet { name, source })
                if name == "New Person" && matches!(*source, NotDone::NotAllowed)
        ));
        assert_eq!(*calls.lock(), ["create new New Person 1"]);
    }

    #[test]
    fn a_hash_is_never_shown_where_a_deed_is_written_out() {
        let deed = AccountDeed::Password(1000, Secret::of("$y$secret"));

        assert!(!format!("{deed:?}").contains("secret"));
    }
}
