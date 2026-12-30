use std::{
    collections::HashMap,
    future::poll_fn,
    pin::Pin,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    task::{Poll, Waker},
    thread,
    time::Duration,
};

use futures_core::Stream;
use parking_lot::Mutex;
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant, block_on,
    connection::Builder, fdo, interface, message::Type,
};

use crate::patience::Patience;

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const AGENTS: &str = "org.bluez.AgentManager1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const AGENT_AT: &str = "/vde/agent";

type Said = HashMap<String, OwnedVariant>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Said>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    Headphones,
    Keyboard,
    Mouse,
    Phone,
    #[default]
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub name: String,
    pub sort: Sort,
    pub is_known: bool,
    pub is_joined: bool,
    pub battery: Option<u8>,
    path: OwnedObjectPath,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bluetooth {
    pub is_on: bool,
    pub is_looking: bool,
    pub peers: Vec<Peer>,
    adapter: OwnedObjectPath,
}

#[derive(Clone, Debug)]
pub struct Question {
    pub number: Option<String>,
    pub wants_an_answer: bool,
    answer: Answer,
}

#[derive(Clone, Debug)]
pub enum Told {
    State(Option<Bluetooth>),
    Asked(Question),
    AskedNoMore,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Radio {
    asks: Sender<Ask>,
}

#[derive(Clone, Debug)]
enum Ask {
    Turn(bool),
    Look(bool),
    Join(Peer),
    Leave(Peer),
    Forget(Peer),
    Changed,
    Lost,
}

#[derive(Clone, Debug, Default)]
struct Answer(Arc<Mutex<(Option<bool>, Option<Waker>)>>);

struct Agent<T> {
    told: Arc<T>,
}

impl Question {
    pub fn answer(&self, is_yes: bool) {
        let (answer, waker) = &mut *self.answer.0.lock();

        *answer = Some(is_yes);

        if let Some(waker) = waker.take() {
            waker.wake();
        }
    }
}

impl Answer {
    async fn given(&self) -> bool {
        poll_fn(|context| {
            let (answer, waker) = &mut *self.0.lock();

            match *answer {
                Some(is_yes) => Poll::Ready(is_yes),
                None => {
                    *waker = Some(context.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }
}

#[interface(name = "org.bluez.Agent1")]
impl<T: Fn(Told) -> bool + Send + Sync + 'static> Agent<T> {
    fn release(&self) {}

    fn request_pin_code(&self, _device: OwnedObjectPath) -> String {
        const USUAL: &str = "0000";

        self.show(USUAL.to_owned());
        USUAL.to_owned()
    }

    fn display_pin_code(&self, _device: OwnedObjectPath, code: String) {
        self.show(code);
    }

    fn display_passkey(&self, _device: OwnedObjectPath, number: u32, _typed: u16) {
        self.show(format!("{number:06}"));
    }

    async fn request_confirmation(&self, _device: OwnedObjectPath, number: u32) -> fdo::Result<()> {
        self.ask(Some(format!("{number:06}"))).await
    }

    async fn request_authorization(&self, _device: OwnedObjectPath) -> fdo::Result<()> {
        self.ask(None).await
    }

    fn authorize_service(&self, _device: OwnedObjectPath, _service: String) {}

    fn cancel(&self) {
        (self.told)(Told::AskedNoMore);
    }
}

impl<T: Fn(Told) -> bool> Agent<T> {
    fn show(&self, number: String) {
        (self.told)(Told::Asked(Question {
            number: Some(number),
            wants_an_answer: false,
            answer: Answer::default(),
        }));
    }

    async fn ask(&self, number: Option<String>) -> fdo::Result<()> {
        let answer = Answer::default();

        (self.told)(Told::Asked(Question {
            number,
            wants_an_answer: true,
            answer: answer.clone(),
        }));

        if answer.given().await {
            Ok(())
        } else {
            Err(fdo::Error::AccessDenied("not wanted".to_owned()))
        }
    }
}

impl Sort {
    fn of(icon: &str) -> Self {
        match icon {
            "audio-headphones" | "audio-headset" | "audio-card" => Self::Headphones,
            "input-keyboard" => Self::Keyboard,
            "input-mouse" | "input-tablet" => Self::Mouse,
            "phone" => Self::Phone,
            _ => Self::Other,
        }
    }
}

impl Radio {
    pub fn watched(told: impl Fn(Told) -> bool + Send + Sync + 'static) -> Self {
        let (asks, asked) = channel();
        let radio = Self { asks: asks.clone() };

        thread::spawn(move || keep_up(&asks, &asked, &Arc::new(told)));
        radio
    }

    pub fn turn(&self, is_on: bool) {
        let _ = self.asks.send(Ask::Turn(is_on));
    }

    pub fn look(&self, is_looking: bool) {
        let _ = self.asks.send(Ask::Look(is_looking));
    }

    pub fn join(&self, peer: Peer) {
        let _ = self.asks.send(Ask::Join(peer));
    }

    pub fn leave(&self, peer: Peer) {
        let _ = self.asks.send(Ask::Leave(peer));
    }

    pub fn forget(&self, peer: Peer) {
        let _ = self.asks.send(Ask::Forget(peer));
    }
}

impl Bluetooth {
    async fn read(connection: &Connection) -> zbus::Result<Option<Self>> {
        let objects: Objects = connection
            .call_method(
                Some(BLUEZ),
                "/",
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )
            .await?
            .body()
            .deserialize()?;

        Ok(Self::of(&objects))
    }

    fn of(objects: &Objects) -> Option<Self> {
        let (adapter, of_the_adapter) = objects
            .iter()
            .filter_map(|(path, said)| Some((path, said.get(ADAPTER)?)))
            .min_by_key(|(path, _)| path.as_str())?;
        let mut peers: Vec<Peer> = objects
            .iter()
            .filter(|(path, _)| path.as_str().starts_with(adapter.as_str()))
            .filter_map(|(path, said)| {
                let about = said.get(DEVICE)?;
                let is_known = taken(about, "Paired").unwrap_or(false);
                let name: Option<String> =
                    taken(about, "Name").or_else(|| is_known.then(|| taken(about, "Alias"))?);

                Some(Peer {
                    name: name?,
                    sort: Sort::of(&taken::<String>(about, "Icon").unwrap_or_default()),
                    is_known,
                    is_joined: taken(about, "Connected").unwrap_or(false),
                    battery: said
                        .get(BATTERY)
                        .and_then(|battery| taken(battery, "Percentage")),
                    path: path.clone(),
                })
            })
            .collect();

        peers.sort_by_cached_key(|peer| {
            (
                !peer.is_joined,
                !peer.is_known,
                peer.name.to_lowercase(),
                peer.path.to_string(),
            )
        });

        Some(Self {
            is_on: taken(of_the_adapter, "Powered").unwrap_or(false),
            is_looking: taken(of_the_adapter, "Discovering").unwrap_or(false),
            peers,
            adapter: adapter.clone(),
        })
    }
}

fn keep_up<T: Fn(Told) -> bool + Send + Sync + 'static>(
    asks: &Sender<Ask>,
    asked: &Receiver<Ask>,
    told: &Arc<T>,
) {
    let mut patience = Patience::default();

    loop {
        let agent = Agent {
            told: Arc::clone(told),
        };
        let reached = block_on(Builder::system().serve_at(AGENT_AT, agent).build());

        if let Ok(connection) = reached {
            let asks = asks.clone();

            thread::spawn(move || {
                let _ = block_on(listen(&asks));
                let _ = asks.send(Ask::Lost);
            });

            if !follow(&connection, asked, told, &mut patience) {
                return;
            }
        }

        if !told(Told::State(None)) {
            return;
        }

        thread::sleep(patience.waits());
    }
}

fn follow<T: Fn(Told) -> bool + Send + Sync + 'static>(
    connection: &Connection,
    asked: &Receiver<Ask>,
    told: &Arc<T>,
    patience: &mut Patience,
) -> bool {
    const AT_REST: Duration = Duration::from_millis(200);

    let mut known = None;

    loop {
        let state = block_on(Bluetooth::read(connection)).ok().flatten();

        if state.is_some() {
            *patience = Patience::default();
        }

        if known.as_ref() != Some(&state) && !told(Told::State(state.clone())) {
            return false;
        }

        known = Some(state.clone());

        let Ok(first) = asked.recv() else {
            return false;
        };

        if matches!(first, Ask::Changed) {
            thread::sleep(AT_REST);
        }

        for ask in std::iter::once(first).chain(asked.try_iter()) {
            match (ask, &state) {
                (Ask::Lost, _) => return true,
                (Ask::Changed, _) | (_, None) => {}
                (ask, Some(state)) => {
                    let (connection, told) = (connection.clone(), Arc::clone(told));
                    let adapter = state.adapter.clone();

                    thread::spawn(move || {
                        if let Err(error) = block_on(ask.done(&connection, &adapter)) {
                            told(Told::Failed(why(&error)));
                        }
                    });
                }
            }
        }
    }
}

impl Ask {
    async fn done(self, connection: &Connection, adapter: &OwnedObjectPath) -> zbus::Result<()> {
        let on_the_adapter = async |method: &str| {
            connection
                .call_method(Some(BLUEZ), adapter, Some(ADAPTER), method, &())
                .await
        };
        let on = async |peer: &Peer, method: &str| {
            connection
                .call_method(Some(BLUEZ), &peer.path, Some(DEVICE), method, &())
                .await
        };

        match self {
            Self::Turn(is_on) => {
                put(connection, adapter, (ADAPTER, "Powered"), is_on).await?;
            }

            Self::Look(true) => {
                let agent = OwnedObjectPath::try_from(AGENT_AT)?;

                connection
                    .call_method(
                        Some(BLUEZ),
                        "/org/bluez",
                        Some(AGENTS),
                        "RegisterAgent",
                        &(agent, "KeyboardDisplay"),
                    )
                    .await
                    .or_else(already)?;
                on_the_adapter("StartDiscovery").await.or_else(already)?;
            }

            Self::Look(false) => {
                let _ = on_the_adapter("StopDiscovery").await;
            }

            Self::Join(peer) => {
                if !peer.is_known {
                    on(&peer, "Pair").await?;
                    put(connection, &peer.path, (DEVICE, "Trusted"), true).await?;
                }

                on(&peer, "Connect").await?;
            }

            Self::Leave(peer) => {
                on(&peer, "Disconnect").await?;
            }

            Self::Forget(peer) => {
                connection
                    .call_method(
                        Some(BLUEZ),
                        adapter,
                        Some(ADAPTER),
                        "RemoveDevice",
                        &(&peer.path,),
                    )
                    .await?;
            }

            Self::Changed | Self::Lost => {}
        }

        Ok(())
    }
}

fn already(error: zbus::Error) -> zbus::Result<zbus::Message> {
    match error {
        zbus::Error::MethodError(name, _, message)
            if matches!(
                name.as_str(),
                "org.bluez.Error.AlreadyExists" | "org.bluez.Error.InProgress"
            ) =>
        {
            Ok(message)
        }
        error => Err(error),
    }
}

fn why(error: &zbus::Error) -> String {
    let zbus::Error::MethodError(name, said, _) = error else {
        return "Bluetooth could not be reached".to_owned();
    };

    match name.rsplit('.').next().unwrap_or_default() {
        "AuthenticationFailed" | "AuthenticationRejected" | "AuthenticationCanceled" => {
            "The other device did not agree".to_owned()
        }
        "ConnectionAttemptFailed" | "AuthenticationTimeout" | "NotAvailable" => {
            "The other device did not answer".to_owned()
        }
        _ => match said.as_deref().map(str::trim) {
            Some(said) if !said.is_empty() => said.to_owned(),
            _ => "That did not work".to_owned(),
        },
    }
}

async fn put(
    connection: &Connection,
    path: &OwnedObjectPath,
    (of, key): (&str, &str),
    is_so: bool,
) -> zbus::Result<()> {
    connection
        .call_method(
            Some(BLUEZ),
            path,
            Some(PROPERTIES),
            "Set",
            &(of, key, Variant::from(is_so)),
        )
        .await
        .map(|_| ())
}

async fn listen(asks: &Sender<Ask>) -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let changed = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(BLUEZ)
        .build()?;
    let started = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, BLUEZ)
        .build()?;
    let mut heard = MessageStream::for_match_rule(changed, &connection, None).await?;
    let mut owned = MessageStream::for_match_rule(started, &connection, None).await?;

    loop {
        let is_over = poll_fn(|context| {
            let heard = Pin::new(&mut heard).poll_next(context);

            if heard.is_ready() {
                heard
            } else {
                Pin::new(&mut owned).poll_next(context)
            }
        })
        .await
        .is_none();

        if is_over || asks.send(Ask::Changed).is_err() {
            return Ok(());
        }
    }
}

fn taken<T: TryFrom<OwnedVariant>>(said: &Said, key: &str) -> Option<T> {
    T::try_from(said.get(key)?.clone()).ok()
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::mpsc::channel, thread};

    use zbus::{OwnedObjectPath, OwnedVariant, Variant, block_on};

    use super::{ADAPTER, Agent, BATTERY, Bluetooth, DEVICE, Objects, Said, Sort, Told};

    fn path(path: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(path).unwrap()
    }

    fn said(said: &[(&str, Variant<'static>)]) -> Said {
        said.iter()
            .map(|(key, value)| {
                (
                    (*key).to_owned(),
                    OwnedVariant::try_from(value.try_clone().unwrap()).unwrap(),
                )
            })
            .collect()
    }

    fn device(name: &'static str, icon: &'static str, is_known: bool, is_joined: bool) -> Said {
        said(&[
            ("Name", name.into()),
            ("Icon", icon.into()),
            ("Paired", is_known.into()),
            ("Connected", is_joined.into()),
        ])
    }

    #[test]
    fn those_that_are_joined_come_first_and_then_those_that_are_known() {
        let nameless = said(&[("Alias", "00-11-22".into()), ("Paired", false.into())]);
        let objects: Objects = HashMap::from([
            (
                path("/org/bluez/hci0"),
                HashMap::from([(ADAPTER.to_owned(), said(&[("Powered", true.into())]))]),
            ),
            (
                path("/org/bluez/hci0/dev_1"),
                HashMap::from([(
                    DEVICE.to_owned(),
                    device("Mouse", "input-mouse", true, false),
                )]),
            ),
            (
                path("/org/bluez/hci0/dev_2"),
                HashMap::from([(DEVICE.to_owned(), device("A phone", "phone", false, false))]),
            ),
            (
                path("/org/bluez/hci0/dev_3"),
                HashMap::from([
                    (
                        DEVICE.to_owned(),
                        device("Phones", "audio-headset", true, true),
                    ),
                    (BATTERY.to_owned(), said(&[("Percentage", 80_u8.into())])),
                ]),
            ),
            (
                path("/org/bluez/hci0/dev_4"),
                HashMap::from([(DEVICE.to_owned(), nameless)]),
            ),
        ]);
        let bluetooth = Bluetooth::of(&objects).unwrap();
        let told: Vec<_> = bluetooth
            .peers
            .iter()
            .map(|peer| (peer.name.as_str(), peer.sort, peer.battery))
            .collect();

        assert!(bluetooth.is_on && !bluetooth.is_looking);
        assert_eq!(
            told,
            [
                ("Phones", Sort::Headphones, Some(80)),
                ("Mouse", Sort::Mouse, None),
                ("A phone", Sort::Phone, None),
            ]
        );
        assert_eq!(Bluetooth::of(&Objects::new()), None);
    }

    #[test]
    fn a_number_is_agreed_on_only_once_the_person_says_so() {
        for is_yes in [true, false] {
            let (says, heard) = channel();
            let agent = Agent {
                told: std::sync::Arc::new(move |told| says.send(told).is_ok()),
            };
            let asked = thread::spawn(move || block_on(agent.ask(Some("012345".to_owned()))));
            let Told::Asked(question) = heard.recv().unwrap() else {
                panic!("nobody was asked");
            };

            assert_eq!(question.number.as_deref(), Some("012345"));
            assert!(question.wants_an_answer && !asked.is_finished());
            question.answer(is_yes);
            assert_eq!(asked.join().unwrap().is_ok(), is_yes);
        }
    }
}
