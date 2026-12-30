use std::{
    collections::HashMap,
    fs::File,
    io::Write,
    os::fd::AsFd,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    backend::ObjectId,
    delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};

use crate::{Error, Result, Wire, given, transfer};

const OURS: &str = "application/x-vde-kept";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copied {
    pub kinds: Vec<(String, Vec<u8>)>,
}

#[derive(Clone, Debug)]
pub enum News {
    Copied(Arc<Copied>),
    NotToBeKept,
    Gone,
}

type Told = Arc<dyn Fn(News) + Send + Sync>;

pub struct Copies {
    queue: EventQueue<Heard>,
    giver: Giver,
    heard: Heard,
}

#[derive(Clone, Debug)]
pub struct Giver {
    manager: ExtDataControlManagerV1,
    device: ExtDataControlDeviceV1,
    handle: QueueHandle<Heard>,
    connection: Connection,
}

struct Heard {
    told: Told,
    offers: HashMap<ObjectId, (ExtDataControlOfferV1, Vec<String>)>,
    is_over: bool,
    number: Arc<AtomicU64>,
}

impl Copied {
    pub fn of(&self, kind: &str) -> Option<&[u8]> {
        self.kinds
            .iter()
            .find(|(known, _)| known == kind)
            .map(|(_, bytes)| bytes.as_slice())
    }

    pub fn size(&self) -> usize {
        self.kinds.iter().map(|(_, bytes)| bytes.len()).sum()
    }

    fn is_cut(&self) -> bool {
        self.of(given::ARE_CUT) == Some(b"1")
            || self
                .of(given::FILES_AND_WHY)
                .is_some_and(|said| said.starts_with(b"cut"))
    }
}

impl Copies {
    pub fn heard(wire: &Wire, told: impl Fn(News) + Send + Sync + 'static) -> Result<Self> {
        let (globals, queue) = registry_queue_init::<Heard>(&wire.connection)
            .map_err(|source| Error::NoRegistry { source })?;
        let handle = queue.handle();
        let manager: ExtDataControlManagerV1 =
            globals
                .bind(&handle, 1..=1, ())
                .map_err(|_| Error::NotOffered {
                    interface: ExtDataControlManagerV1::interface().name,
                })?;
        let seat: WlSeat = globals
            .bind(&handle, 1..=1, ())
            .map_err(|_| Error::NotOffered {
                interface: WlSeat::interface().name,
            })?;

        Ok(Self {
            giver: Giver {
                device: manager.get_data_device(&seat, &handle, ()),
                manager,
                handle,
                connection: wire.connection.clone(),
            },
            queue,
            heard: Heard {
                told: Arc::new(told),
                offers: HashMap::new(),
                is_over: false,
                number: Arc::default(),
            },
        })
    }

    pub fn giver(&self) -> Giver {
        self.giver.clone()
    }

    pub fn go_on(mut self) -> Result<()> {
        while !self.heard.is_over {
            self.queue
                .blocking_dispatch(&mut self.heard)
                .map_err(|source| Error::NotUnderstood {
                    source: Box::new(source),
                })?;
        }

        Ok(())
    }
}

impl Giver {
    pub fn give(&self, copied: &Arc<Copied>) {
        let source = self
            .manager
            .create_data_source(&self.handle, Arc::clone(copied));

        for (kind, _) in &copied.kinds {
            source.offer(kind.clone());
        }

        source.offer(OURS.to_owned());
        self.device.set_selection(Some(&source));
        let _ = self.connection.flush();
    }
}

impl Heard {
    fn read(&self, offer: &ExtDataControlOfferV1, offered: &[String], connection: &Connection) {
        let number = self.number.fetch_add(1, Ordering::Relaxed) + 1;

        if offered.iter().any(|kind| kind == OURS) {
            return;
        }

        if offered.iter().any(|kind| kind == given::SECRET) {
            (self.told)(News::NotToBeKept);
            return;
        }

        let pipes: Vec<_> = worth_keeping(offered)
            .into_iter()
            .filter_map(|kind| {
                let (from, into) = transfer::pipe()?;

                offer.receive(kind.clone(), into.as_fd());
                Some((kind, from))
            })
            .collect();
        let _ = connection.flush();
        let (told, last) = (Arc::clone(&self.told), Arc::clone(&self.number));

        thread::spawn(move || {
            let kinds: Vec<_> = pipes
                .into_iter()
                .filter_map(|(kind, from)| Some((kind, transfer::whole(from).ok()?)))
                .collect();
            let copied = Copied { kinds };

            if last.load(Ordering::Relaxed) == number {
                told(if copied.size() == 0 || copied.is_cut() {
                    News::NotToBeKept
                } else {
                    News::Copied(Arc::new(copied))
                });
            }
        });
    }
}

fn worth_keeping(offered: &[String]) -> Vec<String> {
    const MOST: usize = 16;
    const PICTURES: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];

    let is_a_picture = |kind: &str| kind.starts_with("image/");
    let picture = PICTURES
        .into_iter()
        .find_map(|kind| offered.iter().find(|offered| *offered == kind))
        .or_else(|| offered.iter().find(|kind| is_a_picture(kind)));
    let is_of_x11 = |kind: &str| {
        matches!(
            kind,
            "TARGETS" | "TIMESTAMP" | "MULTIPLE" | "SAVE_TARGETS" | "DELETE"
        )
    };

    offered
        .iter()
        .filter(|kind| !is_a_picture(kind) && !is_of_x11(kind))
        .take(MOST)
        .chain(picture)
        .cloned()
        .collect()
}

impl Dispatch<WlRegistry, GlobalListContents> for Heard {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        (): &(),
        connection: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_device_v1::Event::DataOffer { id } => {
                heard.offers.insert(id.id(), (id, Vec::new()));
            }

            ext_data_control_device_v1::Event::Selection { id: Some(id) } => {
                if let Some((offer, kinds)) = heard.offers.remove(&id.id()) {
                    heard.read(&offer, &kinds, connection);
                    offer.destroy();
                }
            }

            ext_data_control_device_v1::Event::Selection { id: None } => {
                heard.number.fetch_add(1, Ordering::Relaxed);
                (heard.told)(News::Gone);
            }

            ext_data_control_device_v1::Event::PrimarySelection { id: Some(id) } => {
                if let Some((offer, _)) = heard.offers.remove(&id.id()) {
                    offer.destroy();
                }
            }

            ext_data_control_device_v1::Event::Finished => heard.is_over = true,
            _ => {}
        }
    }

    event_created_child!(Heard, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        offer: &ExtDataControlOfferV1,
        event: ext_data_control_offer_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_data_control_offer_v1::Event::Offer { mime_type } = event
            && let Some((_, kinds)) = heard.offers.get_mut(&offer.id())
        {
            kinds.push(mime_type);
        }
    }
}

impl Dispatch<ExtDataControlSourceV1, Arc<Copied>> for Heard {
    fn event(
        _: &mut Self,
        source: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        copied: &Arc<Copied>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd } => {
                let copied = Arc::clone(copied);

                thread::spawn(move || {
                    if let Some(bytes) = copied.of(&mime_type) {
                        let _ = File::from(fd).write_all(bytes);
                    }
                });
            }

            ext_data_control_source_v1::Event::Cancelled => source.destroy(),
            _ => {}
        }
    }
}

delegate_noop!(Heard: ExtDataControlManagerV1);
delegate_noop!(Heard: ignore WlSeat);

#[cfg(test)]
mod tests {
    use super::{Copied, worth_keeping};

    #[test]
    fn one_picture_is_kept_and_everything_else_that_says_something() {
        let offered = [
            "TARGETS",
            "image/bmp",
            "image/png",
            "text/html",
            "image/jpeg",
            "UTF8_STRING",
        ]
        .map(str::to_owned);

        assert_eq!(
            worth_keeping(&offered),
            ["text/html", "UTF8_STRING", "image/png"]
        );
        assert_eq!(worth_keeping(&offered[..2]), ["image/bmp"]);
    }

    #[test]
    fn files_that_were_cut_are_told_from_those_copied() {
        let copied = |kind: &str, said: &str| Copied {
            kinds: vec![(kind.to_owned(), said.as_bytes().to_vec())],
        };

        assert!(copied("application/x-kde-cutselection", "1").is_cut());
        assert!(copied("x-special/gnome-copied-files", "cut\nfile:///a").is_cut());
        assert!(!copied("x-special/gnome-copied-files", "copy\nfile:///a").is_cut());
    }
}
