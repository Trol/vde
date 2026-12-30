use std::thread;

use zbus::{Connection, Proxy, block_on, fdo::DBusProxy, proxy::CacheProperties};

const FIRST_PART: &str = "org.mpris.MediaPlayer2.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Play {
    PlayOrPause,
    Stop,
    Next,
    Previous,
}

impl Play {
    pub fn begin(self) {
        thread::spawn(move || block_on(self.done()));
    }

    async fn done(self) -> zbus::Result<()> {
        let connection = Connection::session().await?;
        let names = DBusProxy::new(&connection).await?.list_names().await?;
        let mut players = Vec::new();

        for name in names {
            if !name.as_str().starts_with(FIRST_PART) || name.as_str().ends_with(".playerctld") {
                continue;
            }

            let player: Proxy<'_> = zbus::proxy::Builder::new(&connection)
                .destination(name.clone())
                .path("/org/mpris/MediaPlayer2")
                .interface("org.mpris.MediaPlayer2.Player")
                .cache_properties(CacheProperties::No)
                .build()
                .await?;
            let status: String = player
                .get_property("PlaybackStatus")
                .await
                .unwrap_or_default();

            players.push((rank_of(&status), player));
        }

        let Some((_, player)) = players.into_iter().min_by_key(|(rank, _)| *rank) else {
            return Ok(());
        };

        player.call(self.method(), &()).await
    }

    const fn method(self) -> &'static str {
        match self {
            Self::PlayOrPause => "PlayPause",
            Self::Stop => "Stop",
            Self::Next => "Next",
            Self::Previous => "Previous",
        }
    }
}

fn rank_of(status: &str) -> u8 {
    match status {
        "Playing" => 0,
        "Paused" => 1,
        _ => 2,
    }
}
