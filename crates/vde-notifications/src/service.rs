use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, mpsc::Receiver},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use parking_lot::Mutex;
use vde_core::{Picture, Pixels, Size, path_of};
use vde_programs::{Dress, Shelf, picture_of};
use vde_toolkit::{
    Art,
    config::{Notifiers, Settings},
    theme::Appearance,
};
use zbus::{Connection, OwnedVariant, block_on, connection::Builder, interface};

use crate::{
    board::{Board, Said, Why, ends_at},
    error::{Error, Result},
    notice::{Notice, Share, Urgency},
    picture::{self, BADGE, LARGEST, art_of, face_of},
};

const NAME: &str = "org.freedesktop.Notifications";
const PLACE: &str = "/org/freedesktop/Notifications";
const CENTRE: &str = "vde.Notifications1";

const WITH_ICONS: u32 = 1;
const NEVER_SHOWN: u32 = 2;

type Hints = HashMap<String, OwnedVariant>;
type Sent = (
    u32,
    String,
    String,
    String,
    u64,
    bool,
    Vec<(String, String)>,
    (i32, i32, Vec<u8>),
    (i32, i32, Vec<u8>),
    u32,
);

enum SettingsFrom {
    Person,
    #[cfg(test)]
    File(PathBuf),
    #[cfg(test)]
    Fixed(Box<Settings>),
}

struct Service {
    board: Arc<Board>,
    icons: Mutex<Shelf>,
    known: Mutex<HashSet<String>>,
    notifiers: Option<PathBuf>,
    settings: SettingsFrom,
}

struct Centre {
    board: Arc<Board>,
}

impl Service {
    fn picture_for(&self, hints: &Hints, is_round: bool) -> Option<Art> {
        let drawn = |name| sent(hints, name).map(|pixels| art_of(&pixels, is_round));
        let named = || {
            let name = ["image-path", "image_path"]
                .into_iter()
                .find_map(|name| said::<String>(hints, name))?;

            if is_a_file(&name) {
                self.icon(&name, LARGEST)
                    .map(|picture| art_of(&picture, is_round))
            } else {
                self.icon(&name, LARGEST)
                    .map(|picture| face_of(&picture, is_round))
            }
        };

        ["image-data", "image_data"]
            .into_iter()
            .find_map(drawn)
            .or_else(named)
            .or_else(|| drawn("icon_data"))
    }

    fn badge_for(&self, app_icon: &str, program: &str, hints: &Hints) -> Option<Picture> {
        self.icon(app_icon, BADGE)
            .or_else(|| self.icon(&said::<String>(hints, "desktop-entry")?, BADGE))
            .or_else(|| {
                let guessed = program.to_lowercase();

                (!guessed.contains('/'))
                    .then(|| self.icon(&guessed, BADGE))
                    .flatten()
            })
    }

    fn icon(&self, name: &str, side: u32) -> Option<Picture> {
        if name.is_empty() {
            return None;
        }

        if name.starts_with("file://") {
            let path = path_of(name)?;

            return picture_of(&path, side);
        }

        if name.starts_with('/') {
            return picture_of(Path::new(name), side);
        }

        let settings = self.settings();
        let dress = Dress {
            theme: settings.icons.theme.clone(),
            folders: settings.folders(),
            is_on_dark: settings.appearance == Appearance::Dark,
            accent: Some(settings.accent_on_dark()),
        };
        let mut icons = self.icons.lock();

        icons.icons(&dress).drawn(name, side)
    }

    fn settings(&self) -> Settings {
        match &self.settings {
            SettingsFrom::Person => Settings::load().unwrap_or_default(),
            #[cfg(test)]
            SettingsFrom::File(path) => Settings::read(path).unwrap_or_default(),
            #[cfg(test)]
            SettingsFrom::Fixed(settings) => (**settings).clone(),
        }
    }

    fn remember(&self, sender: &str) {
        let Some(path) = &self.notifiers else {
            return;
        };
        let key = sender.to_lowercase();
        let mut known = self.known.lock();

        if known.contains(&key) {
            return;
        }

        if Notifiers::remember_in(path, sender).is_ok() {
            known.insert(key);
        }
    }
}

#[interface(name = "org.freedesktop.Notifications")]
impl Service {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec![
            "actions",
            "action-icons",
            "body",
            "icon-static",
            "inline-reply",
            "persistence",
        ]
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
        let plain = Notice::new(app_name, summary, body, &actions);
        let sender = sender_of(&plain.program, &hints);
        let reply =
            plain.answered_by(said::<String>(&hints, "x-kde-reply-placeholder-text").as_deref());
        let category = said::<String>(&hints, "category").unwrap_or_default();

        let is_of_a_person = reply.is_some()
            || ["im", "email", "call"]
                .iter()
                .any(|kind| category.starts_with(kind));
        let is_passing = said(&hints, "transient").unwrap_or(false);
        let share = said(&hints, "value").map(Share::of);

        let answers_the_person = is_passing && share.is_some();
        let notice = Notice {
            urgency,
            picture: self.picture_for(&hints, is_of_a_person),
            badge: (!answers_the_person)
                .then(|| self.badge_for(app_icon, &sender, &hints))
                .flatten(),
            reply,
            has_action_icons: said(&hints, "action-icons").unwrap_or(false),
            stays_after_an_action: said(&hints, "resident").unwrap_or(false),
            is_passing,
            came: now(),
            share,
            icon: app_icon.to_owned(),
            program: sender.clone(),
            ..plain
        };

        if !answers_the_person && !sender.is_empty() {
            self.remember(&sender);
        }

        let wanted = self.settings().notifications;
        let is_silenced = wanted.is_quiet || wanted.is_silenced(&sender);

        if is_silenced && urgency != Urgency::Critical && !answers_the_person {
            return self.board.miss(notice, replaces_id);
        }

        let usual = (wanted.seconds > 0).then(|| Duration::from_secs(wanted.seconds.into()));
        let ends = ends_at(Instant::now(), urgency.lasts(expire_timeout, usual));

        self.board.pin(notice, replaces_id, ends)
    }

    fn close_notification(&self, id: u32) {
        self.board.close(&[id], Why::Withdrawn);
    }
}

#[interface(name = "vde.Notifications1")]
impl Centre {
    fn count(&self) -> u32 {
        self.board.how_many_were_missed() as u32
    }

    fn missed(&self) -> Vec<Sent> {
        self.board.missed().into_iter().map(Sent::from).collect()
    }

    fn clear(&self, ids: Vec<u32>) {
        self.board.close(&ids, Why::Dismissed);
    }

    fn choose(&self, id: u32, action: &str) {
        self.board.choose(id, action);
    }
}

impl From<Notice> for Sent {
    fn from(notice: Notice) -> Self {
        let pixels = |picture: Option<&Picture>| {
            picture.map_or_else(Default::default, |picture| {
                (
                    picture.size.width,
                    picture.size.height,
                    picture.bytes.clone(),
                )
            })
        };
        let marks = u32::from(notice.has_action_icons) * WITH_ICONS
            + u32::from(notice.was_never_shown) * NEVER_SHOWN;

        (
            notice.id,
            notice.program,
            notice.summary,
            notice.body,
            notice.came,
            notice.urgency == Urgency::Critical,
            notice
                .actions
                .into_iter()
                .map(|action| (action.key, action.name))
                .collect(),
            pixels(notice.picture.as_ref().map(|art| &art.picture)),
            pixels(notice.badge.as_ref()),
            marks,
        )
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

pub fn offered(board: &Arc<Board>, said: Receiver<Said>) -> Result<()> {
    let builder = Builder::session().name(NAME);
    let bus =
        block_on(served_with(builder, board, SettingsFrom::Person, Notifiers::place()).build())
            .map_err(|source| Error::NotOffered {
                source: Box::new(source),
            })?;

    thread::spawn(move || tell_of(&bus, &said));
    Ok(())
}

fn served_with<'a>(
    builder: Builder<'a>,
    board: &Arc<Board>,
    settings: SettingsFrom,
    notifiers: Option<PathBuf>,
) -> Builder<'a> {
    let clock = Arc::clone(board);

    thread::spawn(move || clock.keep_time());

    let known = notifiers
        .as_deref()
        .map(Notifiers::load_from)
        .unwrap_or_default()
        .all()
        .iter()
        .map(|name| name.to_lowercase())
        .collect();
    let service = Service {
        board: Arc::clone(board),
        icons: Mutex::default(),
        known: Mutex::new(known),
        notifiers,
        settings,
    };
    let centre = Centre {
        board: Arc::clone(board),
    };

    builder.serve_at(PLACE, service).serve_at(PLACE, centre)
}

fn sender_of(program: &str, hints: &Hints) -> String {
    if !program.is_empty() {
        return program.to_owned();
    }

    said::<String>(hints, "desktop-entry")
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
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

            Said::Missed { count } => {
                block_on(bus.emit_signal(None::<&str>, PLACE, CENTRE, "Changed", &(count as u32,)))
            }

            Said::Chosen { id, action } => {
                block_on(bus.emit_signal(None::<&str>, PLACE, NAME, "ActionInvoked", &(id, action)))
            }

            Said::Replied { id, text } => block_on(bus.emit_signal(
                None::<&str>,
                PLACE,
                NAME,
                "NotificationReplied",
                &(id, text),
            )),
        };
    }
}

fn is_a_file(name: &str) -> bool {
    name.starts_with('/') || name.starts_with("file://")
}

fn sent(hints: &Hints, name: &str) -> Option<Pixels> {
    type Sent = (i32, i32, i32, bool, i32, i32, Vec<u8>);

    let (width, height, stride, has_alpha, bits, letters, bytes) =
        Sent::try_from(hints.get(name)?.try_clone().ok()?).ok()?;

    laid_out((width, height), stride, has_alpha, (bits, letters), &bytes)
}

fn laid_out(
    (width, height): (i32, i32),
    stride: i32,
    has_alpha: bool,
    (bits, letters): (i32, i32),
    bytes: &[u8],
) -> Option<Pixels> {
    const MOST_ACROSS: i32 = 4096;

    let is_known = bits == 8
        && matches!(letters, 3 | 4)
        && (1..=MOST_ACROSS).contains(&width)
        && (1..=MOST_ACROSS).contains(&height)
        && stride >= width * letters;

    if !is_known {
        return None;
    }

    let has_alpha = has_alpha && letters == 4;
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
            let alpha = if has_alpha { said[3] } else { u8::MAX };
            let laid = |part: u8| (u16::from(part) * u16::from(alpha) / 255) as u8;

            *pixel = [laid(said[2]), laid(said[1]), laid(said[0]), alpha];
        }
    }

    let largest = picture::LARGEST as i32;
    let longest = width.max(height);

    let to = Size {
        width: (width * largest / longest).max(1),
        height: (height * largest / longest).max(1),
    };

    Some(if longest > largest {
        vde_picture::scaled(&pixels, to)
    } else {
        pixels
    })
}

fn said<T: TryFrom<OwnedVariant>>(hints: &Hints, name: &str) -> Option<T> {
    T::try_from(hints.get(name)?.try_clone().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        env, fs,
        os::unix::net::UnixStream,
        process::{self, Command},
        sync::{Arc, mpsc::channel},
        thread,
        time::{Duration, Instant},
    };

    use vde_core::{Pixels, Size, address_of};
    use vde_toolkit::{
        Art,
        config::{Notifiers, Settings},
    };
    use zbus::{Connection, Guid, OwnedVariant, Variant, block_on, connection::Builder};

    use super::{Board, CENTRE, NAME, PLACE, Sent, SettingsFrom, laid_out, sent, served_with};
    use crate::notice::{Notice, Urgency};

    const PATIENCE: Duration = Duration::from_secs(5);

    fn reached(board: &Arc<Board>) -> (Connection, Connection) {
        reached_with(board, SettingsFrom::Fixed(Box::default()), None)
    }

    fn reached_with(
        board: &Arc<Board>,
        settings: SettingsFrom,
        notifiers: Option<std::path::PathBuf>,
    ) -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let board = Arc::clone(board);

        let server = thread::spawn(move || {
            let builder = Builder::unix_stream(theirs).server(Guid::generate()).p2p();

            block_on(served_with(builder, &board, settings, notifiers).build()).unwrap()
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
        notify_as(client, "Mail", replaces, hints, lasts)
    }

    fn notify_as(
        client: &Connection,
        program: &str,
        replaces: u32,
        hints: &HashMap<&str, Variant<'_>>,
        lasts: i32,
    ) -> u32 {
        let said = (
            program,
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
    fn what_was_missed_is_handed_over_and_cleared() {
        let (says, _said) = channel();
        let board = Arc::new(Board::new(says));
        let (client, _server) = reached(&board);
        let asked = |method: &str| {
            block_on(client.call_method(None::<&str>, PLACE, Some(CENTRE), method, &())).unwrap()
        };

        let missed = Notice {
            picture: Some(Art {
                picture: Pixels::clear(Size {
                    width: 2,
                    height: 2,
                })
                .into(),
                is_wide: false,
            }),
            came: 7,
            ..Notice::new("Mail", "New", "", &["reply", "Reply"].map(str::to_owned))
        };
        let id = board.miss(missed, 0);
        let sent: Vec<Sent> = asked("Missed").body().deserialize().unwrap();
        let reply = ("reply".to_owned(), "Reply".to_owned());

        assert_eq!(asked("Count").body().deserialize::<u32>().unwrap(), 1);
        assert_eq!(
            sent,
            [(
                id,
                "Mail".to_owned(),
                "New".to_owned(),
                String::new(),
                7,
                false,
                vec![reply],
                (2, 2, vec![0; 16]),
                (0, 0, Vec::new()),
                2,
            )]
        );

        block_on(client.call_method(None::<&str>, PLACE, Some(CENTRE), "Clear", &(vec![id],)))
            .unwrap();

        assert_eq!(board.how_many_were_missed(), 0);
    }

    #[test]
    fn a_picture_that_is_sent_is_shown_and_one_that_lies_about_its_size_is_not() {
        let red = [255, 0, 0, 0, 0, 0, 9, 9, 255, 0, 0, 0, 0, 0];
        let picture = laid_out((2, 2), 8, false, (8, 3), &red).unwrap();

        assert_eq!(picture.bytes[..8], [0, 0, 255, 255, 0, 0, 0, 255]);
        assert!(laid_out((2, 3), 8, false, (8, 3), &red).is_none());
        assert!(laid_out((3, 2), 8, false, (8, 3), &red).is_none());
        assert!(laid_out((-1, 2), 8, false, (8, 3), &red).is_none());
        assert!(laid_out((2, 2), 8, false, (16, 3), &red).is_none());

        let large = laid_out((1336, 128), 5344, true, (8, 4), &vec![200; 5344 * 128]).unwrap();

        assert_eq!((large.size.width, large.size.height), (668, 64));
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

    #[test]
    fn a_four_channel_picture_without_alpha_is_opaque() {
        let raw = (
            2_i32,
            1_i32,
            8_i32,
            false,
            8_i32,
            4_i32,
            vec![255_u8, 0, 0, 0, 0, 255, 0, 0],
        );
        let value = OwnedVariant::try_from(Variant::from(raw)).unwrap();
        let hints = HashMap::from([("image-data".to_owned(), value)]);
        let picture = sent(&hints, "image-data").unwrap();

        assert_eq!(picture.bytes, [0, 0, 255, 255, 0, 255, 0, 255]);

        let with_alpha = laid_out((1, 1), 4, true, (8, 4), &[200, 0, 0, 0]).unwrap();

        assert_eq!(with_alpha.bytes, [0, 0, 0, 0]);
    }

    #[test]
    fn a_file_address_with_spaces_is_decoded_and_a_named_pipe_returns_at_once() {
        const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">
            <rect width="1" height="1" fill="#00ff00"/></svg>"##;

        let folder = env::temp_dir().join(format!("vde-notify-icon-{}", process::id()));
        let icon = folder.join("my icon.svg");
        let pipe = folder.join("pipe");

        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(&folder).unwrap();
        fs::write(&icon, SVG).unwrap();

        assert!(
            Command::new("mkfifo")
                .arg(&pipe)
                .status()
                .unwrap()
                .success()
        );

        let (says, _said) = channel();
        let board = Arc::new(Board::new(says));
        let (client, _server) = reached(&board);
        let address = address_of(&icon);
        let hints = HashMap::from([("image-path", Variant::from(address.as_str()))]);

        notify(&client, 0, &hints, 0);

        let notices = board.notices();

        assert_eq!(notices.len(), 1);
        assert!(notices[0].picture.is_some());

        let (done, waited) = channel();
        let pipe_path = pipe.to_string_lossy().into_owned();

        thread::spawn(move || {
            let hints = HashMap::from([("image-path", Variant::from(pipe_path.as_str()))]);

            let id = notify(&client, 0, &hints, 0);

            let _ = done.send(id);
        });

        let id = waited.recv_timeout(Duration::from_millis(500));
        let _ = fs::remove_dir_all(&folder);

        let id = id.expect("notify hung on a named pipe");
        let pipe_notice = board
            .notices()
            .into_iter()
            .find(|notice| notice.id == id)
            .unwrap();

        assert!(pipe_notice.picture.is_none());
    }

    #[test]
    fn a_silenced_program_goes_to_the_centre_unless_urgent_and_senders_are_remembered() {
        let folder = env::temp_dir().join(format!(
            "vde-notify-silenced-{}-{:?}",
            process::id(),
            thread::current().id()
        ));
        let settings_path = folder.join("settings.toml");
        let notifiers_path = folder.join("state/notifiers");

        fs::create_dir_all(&folder).unwrap();
        Settings::change_at(&settings_path, |settings| {
            settings.notifications.silence("Chat", true);
        })
        .unwrap();

        let (says, _said) = channel();
        let board = Arc::new(Board::new(says));
        let (client, _server) = reached_with(
            &board,
            SettingsFrom::File(settings_path),
            Some(notifiers_path.clone()),
        );

        let allowed = notify_as(&client, "Mail", 0, &HashMap::new(), 0);
        let silenced = notify_as(&client, "Chat", 0, &HashMap::new(), 0);
        let urgent = notify_as(
            &client,
            "Chat",
            0,
            &HashMap::from([("urgency", Variant::from(2_u8))]),
            0,
        );
        let osd_hints = HashMap::from([
            ("transient", Variant::from(true)),
            ("value", Variant::from(50_i32)),
        ]);
        let osd = notify_as(&client, "VDE", 0, &osd_hints, 0);

        let shown: Vec<u32> = board.notices().iter().map(|notice| notice.id).collect();
        let missed: Vec<u32> = board.missed().iter().map(|notice| notice.id).collect();

        assert_eq!(shown, [allowed, urgent, osd]);
        assert_eq!(missed, [silenced]);
        assert_eq!(
            Notifiers::load_from(&notifiers_path).all(),
            ["Chat", "Mail"]
        );

        fs::remove_dir_all(&folder).unwrap();
    }
}
