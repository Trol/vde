use std::{collections::HashMap, fs::File, io::Write, sync::Arc};

use vde_programs::FLATPAK;
use vde_vault::Bytes;
use zbus::{Connection, OwnedFd, OwnedObjectPath, OwnedVariant, interface, message::Header};

use crate::{askers::is_the_portal, host::Host};

pub const PLACE: &str = "/org/freedesktop/portal/desktop";
pub const NAME: &str = "org.freedesktop.impl.portal.desktop.vde.secrets";

pub struct Portal(pub Arc<Host>);

#[interface(name = "org.freedesktop.impl.portal.Secret")]
impl Portal {
    async fn retrieve_secret(
        &self,
        _handle: OwnedObjectPath,
        app_id: String,
        fd: OwnedFd,
        _options: HashMap<String, OwnedVariant>,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> (u32, HashMap<String, OwnedVariant>) {
        const DONE: u32 = 0;
        const FAILED: u32 = 2;

        let asker = header.sender().map(|sender| sender.as_str());

        if !is_the_portal(asker, bus).await {
            eprintln!("vde-secrets: only the portal is given what a sandbox keeps");
            return (FAILED, HashMap::new());
        }

        let program = format!("{FLATPAK}{app_id}");

        if app_id.is_empty() || !self.0.waits_until_open(&program).await {
            return (FAILED, HashMap::new());
        }

        let own = self.0.does(move |safe| safe.own_of(&program)).await;
        let answered = match own {
            Ok(own) => smol::unblock(move || written(&own, fd)).await,

            Err(refusal) => {
                eprintln!("vde-secrets: {refusal}");
                return (FAILED, HashMap::new());
            }
        };

        match answered {
            Ok(()) => (DONE, HashMap::new()),

            Err(error) => {
                eprintln!("vde-secrets: a sandbox did not take its secret: {error}");
                (FAILED, HashMap::new())
            }
        }
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        1
    }
}

fn written(own: &Bytes, to: OwnedFd) -> std::io::Result<()> {
    File::from(std::os::fd::OwnedFd::from(to)).write_all(own.reveal())
}
