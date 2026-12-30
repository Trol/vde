use std::{
    collections::HashMap,
    sync::{Arc, mpsc::Receiver},
    thread,
    time::Duration,
};

use parking_lot::Mutex;
use vde_core::{Picture, Pixels, Size};
use vde_programs::Shelf;
use vde_toolkit::{config::Settings, theme::Appearance};
use zbus::{Connection, OwnedVariant, block_on, connection::Builder, interface};

use crate::{
    board::{Board, Said, Why},
    error::{Error, Result},
    notice::{Notice, Urgency},
};

const NAME: &str = "org.freedesktop.Notifications";
const PLACE: &str = "/org/freedesktop/Notifications";

const SIDE: u32 = 64;

type Hints = HashMap<String, OwnedVariant>;

struct Service {
    board: Arc<Board>,
    icons: Mutex<Shelf>,
}

impl Service {
    fn picture_for(&self, app_icon: &str, hints: &Hints) -> Option<Picture> {
        ["image-data", "image_data", "icon_data"]
            .into_iter()
            .find_map(|name| sent(hints, name))
            .or_else(|| {
                let named = ["image-path", "image_path"]
                    .into_iter()
                    .find_map(|name| said::<String>(hints, name));

                self.icon(&named?)
            })
            .or_else(|| self.icon(app_icon))
            .or_else(|| self.icon(&said::<String>(hints, "desktop-entry")?))
    }

    fn icon(&self, name: &str) -> Option<Picture> {
        let name = name.strip_prefix("file://").unwrap_or(name);

        if name.is_empty() {
            return None;
        }

        let settings = Settings::load().unwrap_or_default();
        let is_dark = settings.appearance == Appearance::Dark;
        let mut icons = self.icons.lock();

        icons
            .icons(settings.icons.theme.as_deref(), is_dark)
            .drawn(name, SIDE)
    }
}

#[interface(name = "org.freedesktop.Notifications")]
impl Service {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["actions", "body"]
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("vde-notifications", "VDE", env!("CARGO_PKG_VERSION"), "1.2")
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<String>,
        hints: Hints,
        expire_timeout: i32,
    ) -> u32 {
        let urgency = Urgency::of(said::<u8>(&hints, "urgency").unwrap_or(1));
        let notice = Notice {
            urgency,
            picture: self.picture_for(app_icon, &hints),
            stays_after_an_action: said(&hints, "resident").unwrap_or(false),
            ..Notice::new(app_name, summary, body, &actions)
        };
        let (id, edition) = self.board.pin(notice, replaces_id);

        if let Some(lasts) = urgency.lasts(expire_timeout, usual_time()) {
            let board = Arc::clone(&self.board);

            thread::spawn(move || {
                thread::sleep(lasts);
                board.expire(id, edition);
            });
        }

        id
    }

    fn close_notification(&self, id: u32) {
        self.board.close(id, Why::Withdrawn);
    }
}

fn usual_time() -> Option<Duration> {
    let seconds = Settings::load().unwrap_or_default().notifications.seconds;

    (seconds > 0).then(|| Duration::from_secs(seconds.into()))
}

pub fn offered(board: &Arc<Board>, said: Receiver<Said>) -> Result<()> {
    let builder = Builder::session().name(NAME);
    let bus = block_on(served(builder, board).build()).map_err(|source| Error::NotOffered {
        source: Box::new(source),
    })?;

    thread::spawn(move || tell_of(&bus, &said));
    Ok(())
}

fn served<'a>(builder: Builder<'a>, board: &Arc<Board>) -> Builder<'a> {
    builder.serve_at(
        PLACE,
        Service {
            board: Arc::clone(board),
            icons: Mutex::default(),
        },
    )
}

fn tell_of(bus: &Connection, said: &Receiver<Said>) {
    for said in said {
        let _ = match said {
            Said::Closed { id, why } => block_on(bus.emit_signal(
                None::<&str>,
                PLACE,
                NAME,
                "NotificationClosed",
                &(id, why as u32),
            )),
            Said::Chosen { id, action } => {
                block_on(bus.emit_signal(None::<&str>, PLACE, NAME, "ActionInvoked", &(id, action)))
            }
        };
    }
}

fn sent(hints: &Hints, name: &str) -> Option<Picture> {
    type Sent = (i32, i32, i32, bool, i32, i32, Vec<u8>);

    let (width, height, stride, _, bits, letters, bytes) =
        Sent::try_from(hints.get(name)?.try_clone().ok()?).ok()?;

    laid_out((width, height), stride, (bits, letters), &bytes)
}

fn laid_out(
    (width, height): (i32, i32),
    stride: i32,
    (bits, letters): (i32, i32),
    bytes: &[u8],
) -> Option<Picture> {
    const MOST_ACROSS: i32 = 4096;

    let is_known = bits == 8
        && matches!(letters, 3 | 4)
        && (1..=MOST_ACROSS).contains(&width)
        && (1..=MOST_ACROSS).contains(&height)
        && stride >= width * letters;

    if !is_known {
        return None;
    }

    let (stride, letters) = (stride as usize, letters as usize);
    let mut pixels = Pixels::clear(Size { width, height });
    let rows = pixels
        .bytes
        .chunks_exact_mut(width as usize * Pixels::BYTES_OF_ONE);

    for (at, row) in rows.enumerate() {
        let from = bytes.get(at * stride..)?.get(..width as usize * letters)?;

        for (pixel, said) in row
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(from.chunks_exact(letters))
        {
            let alpha = said.get(3).copied().unwrap_or(u8::MAX);
            let laid = |part: u8| (u16::from(part) * u16::from(alpha) / 255) as u8;

            *pixel = [laid(said[2]), laid(said[1]), laid(said[0]), alpha];
        }
    }

    let side = SIDE as i32;
    let longest = width.max(height);
    let to = Size {
        width: (width * side / longest).max(1),
        height: (height * side / longest).max(1),
    };

    Some(if longest > side {
        vde_picture::scaled(&pixels, to).into()
    } else {
        pixels.into()
    })
}

fn said<T: TryFrom<OwnedVariant>>(hints: &Hints, name: &str) -> Option<T> {
    T::try_from(hints.get(name)?.try_clone().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        os::unix::net::UnixStream,
        sync::{Arc, mpsc::channel},
        thread,
        time::{Duration, Instant},
    };

    use zbus::{Connection, Guid, Variant, block_on, connection::Builder};

    use super::{Board, NAME, PLACE, laid_out, served};
    use crate::notice::Urgency;

    const PATIENCE: Duration = Duration::from_secs(5);

    fn reached(board: &Arc<Board>) -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let board = Arc::clone(board);
        let server = thread::spawn(move || {
            let builder = Builder::unix_stream(theirs).server(Guid::generate()).p2p();

            block_on(served(builder, &board).build()).unwrap()
        });
        let client = block_on(Builder::unix_stream(ours).p2p().build()).unwrap();

        (client, server.join().unwrap())
    }

    fn notify(
        client: &Connection,
        replaces: u32,
        hints: &HashMap<&str, Variant<'_>>,
        lasts: i32,
    ) -> u32 {
        let said = (
            "Mail",
            replaces,
            "",
            "New mail",
            "From <b>A</b>",
            vec!["default", ""],
            hints,
            lasts,
        );

        block_on(client.call_method(None::<&str>, PLACE, Some(NAME), "Notify", &said))
            .unwrap()
            .body()
            .deserialize()
            .unwrap()
    }

    #[test]
    fn a_program_pins_a_notice_replaces_it_and_takes_it_back() {
        let (says, _said) = channel();
        let board = Arc::new(Board::new(says));
        let (client, _server) = reached(&board);

        let id = notify(&client, 0, &HashMap::new(), 0);
        let hints = HashMap::from([
            ("urgency", Variant::from(2_u8)),
            ("resident", Variant::from(true)),
        ]);

        assert_eq!(notify(&client, id, &hints, -1), id);

        let notices = board.notices();

        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].body, "From A");
        assert_eq!(notices[0].urgency, Urgency::Critical);
        assert!(notices[0].stays_after_an_action);

        block_on(client.call_method(None::<&str>, PLACE, Some(NAME), "CloseNotification", &id))
            .unwrap();

        assert!(board.notices().is_empty());
    }

    #[test]
    fn a_picture_that_is_sent_is_shown_and_one_that_lies_about_its_size_is_not() {
        let red = [255, 0, 0, 0, 0, 0, 9, 9].repeat(2);
        let picture = laid_out((2, 2), 8, (8, 3), &red).unwrap();

        assert_eq!(picture.bytes[..8], [0, 0, 255, 255, 0, 0, 0, 255]);
        assert!(laid_out((2, 3), 8, (8, 3), &red).is_none());
        assert!(laid_out((3, 2), 8, (8, 3), &red).is_none());
        assert!(laid_out((-1, 2), 8, (8, 3), &red).is_none());
        assert!(laid_out((2, 2), 8, (16, 3), &red).is_none());

        let large = laid_out((256, 128), 1024, (8, 4), &vec![200; 1024 * 128]).unwrap();

        assert_eq!((large.size.width, large.size.height), (64, 32));
    }

    #[test]
    fn a_notice_goes_when_its_time_is_over() {
        let (says, _said) = channel();
        let board = Arc::new(Board::new(says));
        let (client, _server) = reached(&board);
        let until = Instant::now() + PATIENCE;

        notify(&client, 0, &HashMap::new(), 20);

        while !board.notices().is_empty() {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(5));
        }
    }
}
