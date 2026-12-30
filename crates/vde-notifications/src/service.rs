use std::{
    collections::HashMap,
    sync::{Arc, mpsc::Receiver},
    thread,
};

use zbus::{Connection, OwnedVariant, block_on, connection::Builder, interface};

use crate::{
    board::{Board, Said, Why},
    error::{Error, Result},
    notice::{Notice, Urgency},
};

const NAME: &str = "org.freedesktop.Notifications";
const PLACE: &str = "/org/freedesktop/Notifications";

type Hints = HashMap<String, OwnedVariant>;

struct Service {
    board: Arc<Board>,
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
        _app_icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<String>,
        hints: Hints,
        expire_timeout: i32,
    ) -> u32 {
        let urgency = Urgency::of(said::<u8>(&hints, "urgency").unwrap_or(1));
        let notice = Notice {
            urgency,
            stays_after_an_action: said(&hints, "resident").unwrap_or(false),
            ..Notice::new(app_name, summary, body, &actions)
        };
        let (id, edition) = self.board.pin(notice, replaces_id);

        if let Some(lasts) = urgency.lasts(expire_timeout) {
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

    use super::{Board, NAME, PLACE, served};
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
