use std::{collections::HashMap, sync::Arc};

use parking_lot::Mutex;
use vde_config::{Settings, Watch};
use zbus::{
    Connection, ObjectPath, ObjectServer, OwnedObjectPath, OwnedVariant, block_on,
    connection::Builder, interface,
};

use crate::{
    error::{Error, Result},
    files::{self, Asked, How, Options, Results},
    wishes::{self, Wishes},
};

const NAME: &str = "org.freedesktop.impl.portal.desktop.vde";
const PLACE: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.impl.portal.Settings";

struct Told {
    wishes: Arc<Mutex<Wishes>>,
}

struct FileChooser;

struct Request {
    asked: Asked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Answered {
    Chosen = 0,
    Cancelled = 1,
    Failed = 2,
}

#[interface(name = "org.freedesktop.impl.portal.Request")]
impl Request {
    fn close(&self) {
        if let Some(child) = &mut *self.asked.lock() {
            let _ = child.kill();
        }
    }
}

#[interface(name = "org.freedesktop.impl.portal.Settings")]
impl Told {
    fn read_all(
        &self,
        namespaces: Vec<String>,
    ) -> HashMap<&'static str, HashMap<&'static str, OwnedVariant>> {
        self.wishes
            .lock()
            .iter()
            .filter(|(namespace, _)| wishes::is_asked_for(namespace, &namespaces))
            .map(|(namespace, wishes)| {
                let wishes = wishes
                    .iter()
                    .filter_map(|(key, wish)| {
                        Some((*key, OwnedVariant::try_from(wish.variant()).ok()?))
                    })
                    .collect();

                (*namespace, wishes)
            })
            .collect()
    }

    fn read(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedVariant> {
        self.wishes
            .lock()
            .get(namespace)
            .and_then(|wishes| wishes.get(key))
            .and_then(|wish| OwnedVariant::try_from(wish.variant()).ok())
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("{namespace} has no {key}")))
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }
}

#[interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooser {
    #[allow(clippy::too_many_arguments)]
    async fn open_file(
        &self,
        handle: OwnedObjectPath,
        _app_id: String,
        parent_window: String,
        title: String,
        options: Options,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Results) {
        chosen(server, handle, How::Open, title, parent_window, options).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn save_file(
        &self,
        handle: OwnedObjectPath,
        _app_id: String,
        parent_window: String,
        title: String,
        options: Options,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Results) {
        chosen(server, handle, How::Save, title, parent_window, options).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn save_files(
        &self,
        handle: OwnedObjectPath,
        _app_id: String,
        parent_window: String,
        title: String,
        options: Options,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Results) {
        chosen(
            server,
            handle,
            How::SaveSeveral,
            title,
            parent_window,
            options,
        )
        .await
    }
}

async fn chosen(
    server: &ObjectServer,
    handle: OwnedObjectPath,
    how: How,
    title: String,
    parent: String,
    options: Options,
) -> (u32, Results) {
    let asked = Asked::default();
    let choosing = files::wanted(how, &title, &parent, &options);
    let handle: ObjectPath<'_> = handle.into();
    let _ = server
        .at(
            &handle,
            Request {
                asked: Arc::clone(&asked),
            },
        )
        .await;

    let (choosing, done) = smol::unblock(move || {
        let done = files::asks(&choosing, &asked);

        (choosing, done)
    })
    .await;

    let _ = server.remove::<Request, _>(&handle).await;

    match done {
        Ok(Some(chosen)) => (
            Answered::Chosen as u32,
            files::told(&chosen, &choosing, &options),
        ),
        Ok(None) => (Answered::Cancelled as u32, Results::new()),

        Err(error) => {
            eprintln!("vde-portal: files could not be chosen: {error}");
            (Answered::Failed as u32, Results::new())
        }
    }
}

fn served<'a>(builder: Builder<'a>, wishes: &Arc<Mutex<Wishes>>) -> Builder<'a> {
    let told = Told {
        wishes: Arc::clone(wishes),
    };

    builder.serve_at(PLACE, told).serve_at(PLACE, FileChooser)
}

pub fn offered(bus: Builder<'_>) -> Result<(Connection, Arc<Mutex<Wishes>>)> {
    let settings = Settings::load().unwrap_or_default();
    let wishes = Arc::new(Mutex::new(wishes::of(&settings)));
    let bus =
        block_on(served(bus.name(NAME), &wishes).build()).map_err(|source| Error::NotOffered {
            source: Box::new(source),
        })?;

    Ok((bus, wishes))
}

pub fn tells_of_changes(bus: &Connection, wishes: &Mutex<Wishes>) -> Result<()> {
    let watch = Watch::new().map_err(|source| Error::NotWatched { source })?;

    loop {
        watch
            .wait()
            .map_err(|source| Error::NotWatched { source })?;

        let Ok(settings) = Settings::load() else {
            continue;
        };
        let after = wishes::of(&settings);
        let before = std::mem::replace(&mut *wishes.lock(), after.clone());

        for (namespace, key, wish) in wishes::changed(&before, &after) {
            let _ = block_on(bus.emit_signal(
                None::<&str>,
                PLACE,
                SETTINGS,
                "SettingChanged",
                &(namespace, key, wish.variant()),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, os::unix::net::UnixStream, sync::Arc, thread};

    use parking_lot::Mutex;
    use vde_config::Settings;
    use zbus::{Connection, Guid, OwnedVariant, block_on, connection::Builder};

    use super::{PLACE, SETTINGS, served};
    use crate::wishes;

    fn reached() -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            let builder = Builder::unix_stream(theirs).server(Guid::generate()).p2p();
            let wishes = Arc::new(Mutex::new(wishes::of(&Settings::default())));

            block_on(served(builder, &wishes).build()).unwrap()
        });
        let client = block_on(Builder::unix_stream(ours).p2p().build()).unwrap();

        (client, server.join().unwrap())
    }

    #[test]
    fn a_program_reads_that_the_desktop_is_dark() {
        let (client, _server) = reached();
        let read = |key: &str| {
            block_on(client.call_method(
                None::<&str>,
                PLACE,
                Some(SETTINGS),
                "Read",
                &(wishes::APPEARANCE, key),
            ))
        };
        let scheme: OwnedVariant = read("color-scheme").unwrap().body().deserialize().unwrap();

        assert_eq!(u32::try_from(scheme).unwrap(), 1);
        assert!(read("nothing").is_err());

        let all: HashMap<String, HashMap<String, OwnedVariant>> = block_on(client.call_method(
            None::<&str>,
            PLACE,
            Some(SETTINGS),
            "ReadAll",
            &(vec!["org.gnome.*"],),
        ))
        .unwrap()
        .body()
        .deserialize()
        .unwrap();

        assert_eq!(all.len(), 1);
        assert!(all[wishes::INTERFACE].contains_key("font-name"));
    }
}
