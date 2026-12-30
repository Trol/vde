use parking_lot::Mutex;
use zbus::{Connection, fdo::DBusProxy, message::Header};

pub async fn is_the_portal(bus: &Connection, header: &Header<'_>) -> bool {
    static KNOWN: Mutex<Option<String>> = Mutex::new(None);

    let Some(asker) = header.sender().map(ToString::to_string) else {
        return true;
    };

    if KNOWN.lock().as_ref() == Some(&asker) {
        return true;
    }

    let is_it = match process_of(bus, &asker).await {
        Some(process) => smol::unblock(move || vde_programs::is_the_portal(process)).await,
        None => false,
    };

    if is_it {
        *KNOWN.lock() = Some(asker);
    } else {
        eprintln!("vde-portal: {asker} is not the portal and is not answered");
    }

    is_it
}

async fn process_of(bus: &Connection, asker: &str) -> Option<u32> {
    DBusProxy::new(bus)
        .await
        .ok()?
        .get_connection_credentials(asker.try_into().ok()?)
        .await
        .ok()?
        .process_id()
}
