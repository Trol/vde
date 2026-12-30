use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

use zbus::{
    Connection, MatchRule, OwnedObjectPath, block_on, connection::Builder, fdo::DBusProxy,
    message::Type,
};

use crate::{
    patience::Patience,
    said::{Said, taken},
    signals::Ears,
};

const FIRST_PART: &str = "org.mpris.MediaPlayer2.";
const AT: &str = "/org/mpris/MediaPlayer2";
const ITSELF: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Play {
    PlayOrPause,
    Stop,
    Next,
    Previous,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playing {
    pub player: String,
    pub program: String,
    pub icon: Option<String>,
    pub title: String,
    pub by: String,
    pub cover: Option<String>,
    pub is_playing: bool,
    pub has_a_next: bool,
    pub has_a_previous: bool,
}

#[derive(Clone, Debug)]
pub struct Players {
    asks: Sender<Ask>,
}

#[derive(Debug)]
enum Ask {
    Do(Play, Option<String>),
    Changed,
    Lost,
}

impl Players {
    pub fn watched(told: impl Fn(Vec<Playing>) -> bool + Send + 'static) -> Self {
        let (asks, asked) = channel();
        let players = Self { asks: asks.clone() };

        thread::spawn(move || keep_up(&asks, &asked, &told));
        players
    }

    pub fn play(&self, play: Play) {
        let _ = self.asks.send(Ask::Do(play, None));
    }

    pub fn play_on(&self, player: String, play: Play) {
        let _ = self.asks.send(Ask::Do(play, Some(player)));
    }
}

impl Play {
    const fn method(self) -> &'static str {
        match self {
            Self::PlayOrPause => "PlayPause",
            Self::Stop => "Stop",
            Self::Next => "Next",
            Self::Previous => "Previous",
        }
    }
}

impl Playing {
    fn of(player: &str, itself: &Said, said: &Said) -> Option<Self> {
        let about: Said = taken(said, "Metadata").unwrap_or_default();
        let status: String = taken(said, "PlaybackStatus")?;
        let text = |said: &Said, key: &str| {
            taken::<String>(said, key).filter(|text| !text.trim().is_empty())
        };
        let by: Vec<String> = taken(&about, "xesam:artist").unwrap_or_default();
        let program = text(itself, "Identity")
            .unwrap_or_else(|| player.trim_start_matches(FIRST_PART).to_owned());

        (status != "Stopped").then(|| Self {
            player: player.to_owned(),
            icon: text(itself, "DesktopEntry"),
            title: text(&about, "xesam:title").unwrap_or_else(|| program.clone()),
            program,
            by: by.join(", "),
            cover: text(&about, "mpris:artUrl")
                .and_then(|cover| Some(plain(cover.strip_prefix("file://")?))),
            is_playing: status == "Playing",
            has_a_next: taken(said, "CanGoNext").unwrap_or(false),
            has_a_previous: taken(said, "CanGoPrevious").unwrap_or(false),
        })
    }
}

fn keep_up(asks: &Sender<Ask>, asked: &Receiver<Ask>, told: &impl Fn(Vec<Playing>) -> bool) {
    const LONGEST_ANSWER: Duration = Duration::from_secs(2);

    let mut patience = Patience::default();

    loop {
        let reached = block_on(Builder::session().method_timeout(LONGEST_ANSWER).build());

        if let Ok(connection) = reached {
            let (asks, heard_on) = (asks.clone(), connection.clone());

            thread::spawn(move || {
                let _ = block_on(listen(&heard_on, &asks));
                let _ = asks.send(Ask::Lost);
            });

            if !follow(&connection, asked, told) {
                return;
            }
        }

        if !told(Vec::new()) {
            return;
        }

        thread::sleep(patience.waits());
    }
}

fn follow(
    connection: &Connection,
    asked: &Receiver<Ask>,
    told: &impl Fn(Vec<Playing>) -> bool,
) -> bool {
    const AT_REST: Duration = Duration::from_millis(50);

    let mut known = Vec::new();

    loop {
        let all = block_on(all_on(connection)).unwrap_or_default();

        if all != known && !told(all.clone()) {
            return false;
        }

        known = all;

        let Ok(first) = asked.recv() else {
            return false;
        };

        if matches!(first, Ask::Changed) {
            thread::sleep(AT_REST);
        }

        for ask in std::iter::once(first).chain(asked.try_iter()) {
            match ask {
                Ask::Lost => return true,
                Ask::Changed => {}

                Ask::Do(play, player) => {
                    let player =
                        player.or_else(|| known.first().map(|playing| playing.player.clone()));

                    if let Some(player) = player {
                        let _ = block_on(connection.call_method(
                            Some(player.as_str()),
                            AT,
                            Some(PLAYER),
                            play.method(),
                            &(),
                        ));
                    }
                }
            }
        }
    }
}

async fn all_on(connection: &Connection) -> zbus::Result<Vec<Playing>> {
    let names = DBusProxy::new(connection).await?.list_names().await?;
    let mut all = Vec::new();

    for name in names {
        let is_a_player =
            name.as_str().starts_with(FIRST_PART) && !name.as_str().ends_with(".playerctld");

        if !is_a_player {
            continue;
        }

        let itself = said_of(connection, name.as_str(), ITSELF)
            .await
            .unwrap_or_default();

        if let Ok(said) = said_of(connection, name.as_str(), PLAYER).await {
            all.extend(Playing::of(name.as_str(), &itself, &said));
        }
    }

    all.sort_by_key(|playing| !playing.is_playing);
    Ok(all)
}

async fn said_of(connection: &Connection, player: &str, of: &str) -> zbus::Result<Said> {
    connection
        .call_method(Some(player), AT, Some(PROPERTIES), "GetAll", &(of,))
        .await?
        .body()
        .deserialize()
}

async fn listen(connection: &Connection, asks: &Sender<Ask>) -> zbus::Result<()> {
    let changed = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(PROPERTIES)
        .path(OwnedObjectPath::try_from(AT)?)
        .build()?;
    let owned = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg0ns(ITSELF)
        .build()?;

    let ears = Ears::open(connection, [changed, owned]).await?;

    if asks.send(Ask::Changed).is_ok() {
        ears.hear(|_| asks.send(Ask::Changed).is_ok()).await;
    }

    Ok(())
}

fn plain(url: &str) -> String {
    let mut bytes = Vec::with_capacity(url.len());
    let mut rest = url.bytes();

    while let Some(byte) = rest.next() {
        let told = (byte == b'%')
            .then(|| url.get(url.len() - rest.len()..url.len() - rest.len() + 2))
            .flatten()
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());

        if let Some(told) = told {
            bytes.push(told);
            rest.next();
            rest.next();
        } else {
            bytes.push(byte);
        }
    }

    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use zbus::Variant;

    use super::{Playing, Said, plain};

    fn said(said: Vec<(&str, Variant<'static>)>) -> Said {
        said.into_iter()
            .map(|(key, value)| (key.to_owned(), value.try_to_owned().unwrap()))
            .collect()
    }

    #[test]
    fn what_plays_is_told_with_who_plays_it() {
        let about: HashMap<String, Variant<'static>> = HashMap::from([
            ("xesam:title".to_owned(), "Volare".into()),
            (
                "xesam:artist".to_owned(),
                vec!["One".to_owned(), "Two".to_owned()].into(),
            ),
            ("mpris:artUrl".to_owned(), "file:///tmp/a%20b.png".into()),
        ]);
        let player = |status: &'static str| {
            said(vec![
                ("PlaybackStatus", status.into()),
                ("CanGoNext", true.into()),
                ("Metadata", about.clone().into()),
            ])
        };
        let itself = said(vec![("Identity", "Music".into())]);

        let playing =
            Playing::of("org.mpris.MediaPlayer2.music", &itself, &player("Playing")).unwrap();

        assert_eq!(playing.program, "Music");
        assert_eq!(playing.title, "Volare");
        assert_eq!(playing.by, "One, Two");
        assert_eq!(playing.cover.as_deref(), Some("/tmp/a b.png"));
        assert!(playing.is_playing && playing.has_a_next && !playing.has_a_previous);

        assert!(
            !Playing::of("a", &itself, &player("Paused"))
                .unwrap()
                .is_playing
        );
        assert_eq!(Playing::of("a", &itself, &player("Stopped")), None);
    }

    #[test]
    fn a_place_is_read_out_of_what_is_written_for_the_web() {
        assert_eq!(plain("/a%20b%C3%A9"), "/a bé");
        assert_eq!(plain("/100%"), "/100%");
        assert_eq!(plain("/5%zz"), "/5%zz");
    }
}
