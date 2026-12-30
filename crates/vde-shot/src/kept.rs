use std::{
    collections::HashMap,
    env,
    ffi::OsString,
    fs::{self, File},
    future::poll_fn,
    io::{self, BufWriter, Read, Write},
    os::fd::AsFd,
    path::{Path, PathBuf},
    pin::Pin,
    process::{self, Child, Command, Stdio},
    task::Poll,
    thread,
    time::{Duration, SystemTime},
};

use futures_core::Stream;
use jiff::ZonedDateTime;
use vde_core::{Pixels, address_of};
use vde_programs::{Mimes, Openers, own_folder};
use wayland_client::Connection as Compositor;
use zbus::{Connection, MatchRule, Message, MessageStream, Variant, block_on, message::Type};

use crate::error::{Error, Result};

const DBUS: &str = "org.freedesktop.DBus";
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_AT: &str = "/org/freedesktop/Notifications";
const OPENS: &str = "default";
const EDITS: &str = "edit";
const SHOWS: &str = "folder";

#[derive(Debug, PartialEq, Eq)]
enum Heard {
    Chosen(String),
    Over,
}

pub fn for_the_person(pixels: &Pixels) -> Result<PathBuf> {
    let folder = own_folder("XDG_PICTURES_DIR", "Pictures")
        .ok_or(Error::NoHome)?
        .join("Screenshots");

    written(pixels, &folder)
}

pub fn for_a_program(pixels: &Pixels) -> Result<PathBuf> {
    const LASTS: Duration = Duration::from_secs(24 * 60 * 60);

    let folder = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".cache")))
        .ok_or(Error::NoHome)?
        .join("vde/shots");
    let is_old = |path: &Path| {
        fs::metadata(path)
            .and_then(|known| known.modified())
            .is_ok_and(|changed| {
                SystemTime::now()
                    .duration_since(changed)
                    .is_ok_and(|age| age > LASTS)
            })
    };

    for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
        if is_old(&entry.path()) {
            let _ = fs::remove_file(entry.path());
        }
    }

    written(pixels, &folder)
}

fn written(pixels: &Pixels, folder: &Path) -> Result<PathBuf> {
    let not_kept = |path: &Path| {
        let path = path.to_path_buf();

        move |source| Error::NotKept { path, source }
    };

    fs::create_dir_all(folder).map_err(not_kept(folder))?;

    let path = free_name(
        folder,
        &ZonedDateTime::now()
            .strftime("%Y-%m-%d %H.%M.%S")
            .to_string(),
    );
    let file = File::create_new(&path).map_err(not_kept(&path))?;

    vde_picture::write_an_opaque_png(pixels, BufWriter::new(file)).map_err(not_kept(&path))?;
    Ok(path)
}

fn free_name(folder: &Path, when: &str) -> PathBuf {
    unused(folder, &format!("Screen {when}"))
}

fn unused(folder: &Path, stem: &str) -> PathBuf {
    let first = folder.join(format!("{stem}.png"));

    std::iter::once(first)
        .chain((2_u32..).map(|count| folder.join(format!("{stem} ({count}).png"))))
        .find(|path| !path.exists())
        .unwrap_or_default()
}

pub fn is_a_png(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("png"))
}

pub fn saved(pixels: &Pixels, chosen: &Path) -> Result<PathBuf> {
    let path = if is_a_png(chosen) {
        chosen.to_path_buf()
    } else {
        let folder = chosen.parent().unwrap_or(Path::new("."));
        let name = chosen.file_name().unwrap_or_default().to_string_lossy();

        unused(folder, &name)
    };

    written_over(pixels, &path).map_err(|source| Error::NotKept {
        path: path.clone(),
        source,
    })?;

    Ok(path)
}

fn written_over(pixels: &Pixels, path: &Path) -> io::Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut name = OsString::from(".");

    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".{}.part", process::id()));

    let part = target.with_file_name(name);
    let written = File::create_new(&part).and_then(|file| {
        let mut into = BufWriter::new(&file);

        vde_picture::write_a_png(pixels, &mut into)?;
        into.flush()?;

        if let Ok(known) = fs::metadata(&target) {
            file.set_permissions(known.permissions())?;
        }

        file.sync_all()?;
        fs::rename(&part, &target)
    });

    if written.is_err() {
        let _ = fs::remove_file(&part);
    }

    written
}

pub fn held(pixels: &Pixels) -> Result<Child> {
    let not_copied = |source| Error::NotCopied { source };
    let mut bytes = Vec::new();

    vde_picture::write_a_png(pixels, &mut bytes).map_err(not_copied)?;

    let mut holder = env::current_exe()
        .and_then(|program| {
            Command::new(program)
                .arg(crate::HOLD)
                .stdin(Stdio::piped())
                .spawn()
        })
        .map_err(not_copied)?;

    if let Some(mut into) = holder.stdin.take() {
        into.write_all(&bytes).map_err(not_copied)?;
    }

    Ok(holder)
}

pub fn waited_for(mut holder: Child) -> Result<()> {
    let status = holder
        .wait()
        .map_err(|source| Error::NotCopied { source })?;

    status
        .success()
        .then_some(())
        .ok_or(Error::NotHeld { status })
}

pub fn hold() -> Result<()> {
    let mut bytes = Vec::new();

    io::stdin()
        .lock()
        .read_to_end(&mut bytes)
        .map_err(|source| Error::NotCopied { source })?;

    vde_toolkit::reached()?.keep_in_the_clipboard(vec![("image/png".to_owned(), bytes)])?;
    Ok(())
}

pub fn offer(path: &Path) -> Result<()> {
    let bytes = fs::read(path).map_err(|source| Error::NotKept {
        path: path.to_path_buf(),
        source,
    })?;
    let address = address_of(path);
    let told = path.to_path_buf();

    let noticed = thread::spawn(move || {
        if let Err(error) = block_on(notice(&told)) {
            eprintln!("vde-shot: nobody was told of the picture: {error}");
        }
    });

    let kept = keep_in_the_clipboard(bytes, &address);
    let _ = noticed.join();

    kept
}

fn keep_in_the_clipboard(bytes: Vec<u8>, address: &str) -> Result<()> {
    let wire = vde_toolkit::reached()?;

    lets_who_waits_go();
    wire.keep_in_the_clipboard(vec![
        ("image/png".to_owned(), bytes),
        (
            "text/uri-list".to_owned(),
            format!("{address}\r\n").into_bytes(),
        ),
    ])?;
    Ok(())
}

fn lets_who_waits_go() {
    let _ = Compositor::connect_to_env().map(|probe| probe.roundtrip());
    let _ = io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .and_then(|told| File::from(told).write_all(b"\n"));
}

async fn notice(path: &Path) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let signals = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(NOTIFICATIONS)
        .build()?;
    let owned = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(DBUS)
        .interface(DBUS)
        .member("NameOwnerChanged")
        .arg(0, NOTIFICATIONS)
        .build()?;

    let mut signals = MessageStream::for_match_rule(signals, &bus, None).await?;
    let mut owned = MessageStream::for_match_rule(owned, &bus, None).await?;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let hints = HashMap::from([("image-path", Variant::from(path.display().to_string()))]);
    let number: u32 = bus
        .call_method(
            Some(NOTIFICATIONS),
            NOTIFICATIONS_AT,
            Some(NOTIFICATIONS),
            "Notify",
            &(
                "Screenshots",
                0_u32,
                "",
                "Picture taken",
                format!("{name}\nIt can be pasted too."),
                vec![OPENS, "Open", EDITS, "Edit", SHOWS, "Show in its folder"],
                hints,
                -1_i32,
            ),
        )
        .await?
        .body()
        .deserialize()?;

    while let Some(answer) = poll_fn(|context| match Pin::new(&mut signals).poll_next(context) {
        Poll::Ready(answer) => Poll::Ready(answer),
        Poll::Pending => Pin::new(&mut owned).poll_next(context),
    })
    .await
    {
        match heard(&answer?, number) {
            Some(Heard::Chosen(action)) => follow(&action, path),
            Some(Heard::Over) => break,
            None => {}
        }
    }

    Ok(())
}

fn heard(message: &Message, number: u32) -> Option<Heard> {
    let header = message.header();

    match (header.interface()?.as_str(), header.member()?.as_str()) {
        (NOTIFICATIONS, "ActionInvoked") => {
            let (of, action): (u32, String) = message.body().deserialize().ok()?;

            (of == number).then_some(Heard::Chosen(action))
        }

        (NOTIFICATIONS, "NotificationClosed") => {
            let (of, _why): (u32, u32) = message.body().deserialize().ok()?;

            (of == number).then_some(Heard::Over)
        }

        (DBUS, "NameOwnerChanged") => {
            let (name, _old, new): (String, String, String) = message.body().deserialize().ok()?;

            (name == NOTIFICATIONS && new.is_empty()).then_some(Heard::Over)
        }

        _ => None,
    }
}

fn follow(action: &str, path: &Path) {
    if action == EDITS {
        let edited = env::current_exe().and_then(|program| {
            Command::new(program)
                .arg(crate::EDIT)
                .arg(path)
                .envs(vde_toolkit::said_to_a_new_program())
                .stdin(Stdio::null())
                .spawn()
        });

        if let Err(error) = edited {
            eprintln!("vde-shot: the picture could not be edited: {error}");
        }

        return;
    }

    if action == SHOWS {
        let files = env::current_exe()
            .map(|program| program.with_file_name("vde-files"))
            .unwrap_or_default();
        let _ = Command::new(files).arg(path).stdin(Stdio::null()).spawn();

        return;
    }

    let mimes = Mimes::load();
    let openers = Openers::load();

    if let Some(program) = openers.of("image/png", &mimes).first() {
        let _ = vde_programs::open(
            program,
            &[path.to_path_buf()],
            &vde_toolkit::said_to_a_new_program(),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use vde_core::{Pixels, Size};
    use zbus::Message;

    use super::{DBUS, Heard, NOTIFICATIONS, NOTIFICATIONS_AT, heard, saved, written};

    #[test]
    fn two_pictures_of_one_moment_are_two_files() {
        let folder = env::temp_dir().join(format!("vde-shot-{}", process::id()));
        let mut pixels = Pixels::clear(Size {
            width: 3,
            height: 2,
        });

        pixels.bytes.fill(u8::MAX);

        let paths = [
            written(&pixels, &folder).unwrap(),
            written(&pixels, &folder).unwrap(),
        ];

        assert_ne!(paths[0], paths[1]);
        assert_eq!(vde_picture::read(&paths[0], 3).unwrap(), pixels);

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_picture_is_saved_over_itself_and_never_over_one_that_was_not_named() {
        let folder = env::temp_dir().join(format!("vde-shot-saved-{}", process::id()));
        let mut pixels = Pixels::clear(Size {
            width: 3,
            height: 2,
        });

        pixels.bytes.fill(u8::MAX);
        fs::create_dir_all(&folder).unwrap();

        let over = folder.join("a.png");
        let other = folder.join("a.jpg");

        fs::write(&over, b"before").unwrap();
        fs::write(folder.join("a.jpg.png"), b"kept").unwrap();

        assert_eq!(saved(&pixels, &over).unwrap(), over);
        assert_eq!(vde_picture::read(&over, 3).unwrap(), pixels);
        assert_eq!(
            saved(&pixels, &other).unwrap(),
            folder.join("a.jpg (2).png")
        );
        assert_eq!(fs::read(folder.join("a.jpg.png")).unwrap(), b"kept");
        assert!(saved(&pixels, &folder.join("gone/a.png")).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 3);

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_notice_waits_for_its_own_closing_or_the_service_leaving() {
        let closed = Message::signal(NOTIFICATIONS_AT, NOTIFICATIONS, "NotificationClosed")
            .build(&(7_u32, 2_u32))
            .unwrap();
        let other_closed = Message::signal(NOTIFICATIONS_AT, NOTIFICATIONS, "NotificationClosed")
            .build(&(8_u32, 2_u32))
            .unwrap();
        let action = Message::signal(NOTIFICATIONS_AT, NOTIFICATIONS, "ActionInvoked")
            .build(&(7_u32, "folder"))
            .unwrap();
        let other_action = Message::signal(NOTIFICATIONS_AT, NOTIFICATIONS, "ActionInvoked")
            .build(&(8_u32, "folder"))
            .unwrap();
        let owner_gone = Message::signal("/org/freedesktop/DBus", DBUS, "NameOwnerChanged")
            .build(&(NOTIFICATIONS, ":1.5", ""))
            .unwrap();
        let owner_came = Message::signal("/org/freedesktop/DBus", DBUS, "NameOwnerChanged")
            .build(&(NOTIFICATIONS, "", ":1.5"))
            .unwrap();
        let other_owner_gone = Message::signal("/org/freedesktop/DBus", DBUS, "NameOwnerChanged")
            .build(&("org.example.Other", ":1.5", ""))
            .unwrap();

        assert_eq!(heard(&closed, 7), Some(Heard::Over));
        assert_eq!(heard(&other_closed, 7), None);
        assert_eq!(heard(&action, 7), Some(Heard::Chosen("folder".to_owned())));
        assert_eq!(heard(&other_action, 7), None);
        assert_eq!(heard(&owner_gone, 7), Some(Heard::Over));
        assert_eq!(heard(&owner_came, 7), None);
        assert_eq!(heard(&other_owner_gone, 7), None);
    }
}
