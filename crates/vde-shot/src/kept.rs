use std::{
    env,
    fs::{self, File},
    future::poll_fn,
    io::BufWriter,
    path::{Path, PathBuf},
    pin::Pin,
    process::Command,
    thread,
    time::{Duration, SystemTime},
};

use futures_core::Stream;
use jiff::ZonedDateTime;
use vde_core::{Pixels, address_of};
use vde_programs::{Mimes, Openers, own_folder};
use zbus::{Connection, MatchRule, MessageStream, Variant, block_on, message::Type};

use crate::error::{Error, Result};

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_AT: &str = "/org/freedesktop/Notifications";
const OPENS: &str = "default";
const SHOWS: &str = "folder";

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
    let first = folder.join(format!("Screen {when}.png"));

    std::iter::once(first)
        .chain((2_u32..).map(|count| folder.join(format!("Screen {when} ({count}).png"))))
        .find(|path| !path.exists())
        .unwrap_or_default()
}

pub fn offer(path: &Path) -> Result<()> {
    let bytes = fs::read(path).map_err(|source| Error::NotKept {
        path: path.to_path_buf(),
        source,
    })?;
    let address = address_of(path);
    let told = path.to_path_buf();

    thread::spawn(move || {
        if let Err(error) = block_on(notice(&told)) {
            eprintln!("vde-shot: nobody was told of the picture: {error}");
        }
    });

    vde_toolkit::reached()?.keep_in_the_clipboard(vec![
        ("image/png".to_owned(), bytes),
        (
            "text/uri-list".to_owned(),
            format!("{address}\r\n").into_bytes(),
        ),
    ])?;
    Ok(())
}

async fn notice(path: &Path) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let chosen = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(NOTIFICATIONS)
        .member("ActionInvoked")
        .build()?;

    let mut answers = MessageStream::for_match_rule(chosen, &bus, None).await?;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let hints = std::collections::HashMap::from([(
        "image-path",
        Variant::from(path.display().to_string()),
    )]);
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
                vec![OPENS, "Open", SHOWS, "Show in its folder"],
                hints,
                -1_i32,
            ),
        )
        .await?
        .body()
        .deserialize()?;

    while let Some(answer) = poll_fn(|context| Pin::new(&mut answers).poll_next(context)).await {
        let Ok((of, action)) = answer?.body().deserialize::<(u32, String)>() else {
            continue;
        };

        if of == number {
            follow(&action, path);
        }
    }

    Ok(())
}

fn follow(action: &str, path: &Path) {
    if action == SHOWS {
        let files = env::current_exe()
            .map(|program| program.with_file_name("vde-files"))
            .unwrap_or_default();
        let _ = Command::new(files).arg(path).spawn();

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

    use super::written;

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
}
