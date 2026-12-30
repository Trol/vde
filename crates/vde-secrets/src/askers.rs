use std::{collections::HashMap, fs, future::poll_fn, path::Path, pin::Pin};

use futures_core::Stream;
use parking_lot::Mutex;
use vde_programs::{APP_IMAGE, FLATPAK};
use zbus::{Connection, MatchRule, MessageStream, fdo::DBusProxy, message::Type};

use crate::safe::Asker;

#[derive(Default)]
pub struct Askers(Mutex<HashMap<String, String>>);

impl Askers {
    pub async fn who(&self, name: Option<&str>, bus: &Connection) -> (Asker, bool) {
        const NEAR: &str = "next to us";

        let Some(name) = name else {
            let asker = Asker {
                name: NEAR.to_owned(),
                program: NEAR.to_owned(),
            };

            return (asker, false);
        };
        let known = self.0.lock().get(name).cloned();
        let is_new = known.is_none();

        let program = match known {
            Some(program) => program,

            None => {
                let program = program_behind(name, bus).await;

                self.0.lock().insert(name.to_owned(), program.clone());
                program
            }
        };

        (
            Asker {
                name: name.to_owned(),
                program,
            },
            is_new,
        )
    }

    pub fn is_gone(&self, name: &str) {
        self.0.lock().remove(name);
    }
}

async fn program_behind(name: &str, bus: &Connection) -> String {
    const UNKNOWN: &str = "?";

    let process = async {
        DBusProxy::new(bus)
            .await
            .ok()?
            .get_connection_credentials(name.try_into().ok()?)
            .await
            .ok()?
            .process_id()
    };

    match process.await {
        Some(process) => smol::unblock(move || program_of(process)).await,
        None => None,
    }
    .unwrap_or_else(|| UNKNOWN.to_owned())
}

pub async fn is_gone(name: &str, bus: &Connection) -> zbus::Result<()> {
    let left = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, name)
        .build()?;
    let mut left = MessageStream::for_match_rule(left, bus, None).await?;
    let is_there = DBusProxy::new(bus)
        .await?
        .name_has_owner(name.try_into()?)
        .await?;

    if is_there {
        poll_fn(|context| Pin::new(&mut left).poll_next(context)).await;
    }

    Ok(())
}

fn program_of(process: u32) -> Option<String> {
    let sandbox = fs::read_to_string(format!("/proc/{process}/root/.flatpak-info"))
        .ok()
        .and_then(|about| flatpak_in(&about));

    sandbox.or_else(|| {
        fs::read_link(format!("/proc/{process}/exe"))
            .ok()
            .map(|program| named(&program))
    })
}

fn flatpak_in(about: &str) -> Option<String> {
    about
        .lines()
        .skip_while(|line| line.trim() != "[Application]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix("name="))
        .map(|name| format!("{FLATPAK}{}", name.trim()))
}

fn named(program: &Path) -> String {
    const IS_GONE: &str = " (deleted)";
    const MOUNTED: &str = "/tmp/.mount_";
    const BY_CHANCE: usize = 6;

    let program = program.to_string_lossy();
    let program = program.strip_suffix(IS_GONE).unwrap_or(&program);
    let app_image = program
        .strip_prefix(MOUNTED)
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(folder, within)| {
            let kept = folder.len().checked_sub(BY_CHANCE)?;

            Some(format!("{APP_IMAGE}{}/{within}", folder.get(..kept)?))
        });

    app_image.unwrap_or_else(|| program.to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{flatpak_in, named, program_of};

    #[test]
    fn a_program_keeps_its_name_when_it_is_updated_or_mounted_elsewhere() {
        for (path, name) in [
            ("/usr/lib/firefox/firefox", "/usr/lib/firefox/firefox"),
            ("/usr/bin/git (deleted)", "/usr/bin/git"),
            (
                "/tmp/.mount_CursorAb12Cd/usr/bin/cursor",
                "appimage:Cursor/usr/bin/cursor",
            ),
            ("/tmp/.mount_x/y", "/tmp/.mount_x/y"),
        ] {
            assert_eq!(named(Path::new(path)), name);
        }
    }

    #[test]
    fn a_flatpak_is_known_by_its_name_and_not_by_a_line_elsewhere() {
        let about =
            "[Context]\nname=no\n[Application]\nname=org.gnome.Geary\n[Instance]\nname=no\n";

        assert_eq!(
            flatpak_in(about).as_deref(),
            Some("flatpak:org.gnome.Geary")
        );
        assert_eq!(flatpak_in("[Instance]\nname=no\n"), None);
    }

    #[test]
    fn this_program_is_known_by_where_it_lies() {
        let own = std::env::current_exe().unwrap();

        assert_eq!(program_of(std::process::id()).as_deref(), own.to_str());
        assert_eq!(program_of(u32::MAX), None);
    }
}
