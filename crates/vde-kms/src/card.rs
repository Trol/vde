use std::{
    fs::{self, OpenOptions},
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use drm::{
    ClientCapability, Device as _, DriverCapability,
    control::{Device as ControlDevice, Event, ModeFlags, PlaneType, connector, crtc, plane},
};
use rustix::fs::{fstat, major, minor};
use vde_core::{DeviceNumber, DmaBuf, Size};

use crate::{
    error::{Error, Result},
    layouts::modifiers_of,
    node::{NOTHING, Node, Properties},
    output::{Output, PointerPlane, Read, Route, clear_for},
    pairing::paired,
    timeline::Timelines,
};

const FOLDER: &str = "/dev/dri";
const PRIMARY_NODE: &str = "card";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u16,
    pub height: u16,
    pub is_interlaced: bool,
    pub hertz: u32,
    pub period: Duration,
}

impl Mode {
    fn of(mode: &drm::control::Mode) -> Self {
        let (width, height) = mode.size();

        Self {
            width,
            height,
            is_interlaced: mode.flags().contains(ModeFlags::INTERLACE),
            hertz: mode.vrefresh(),
            period: period_of(mode),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connector {
    pub name: String,
    pub is_connected: bool,
    pub modes: Vec<Mode>,
    pub edid: Option<Vec<u8>>,
    pub millimetres: Size,
    pub has_variable_refresh: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flip {
    pub crtc: crtc::Handle,
    pub at: Duration,
}

struct Screen {
    info: connector::Info,
    connector: Connector,
    possible: Vec<usize>,
}

pub struct Found {
    pub outputs: Vec<Output>,
    pub dark: Vec<Connector>,
}

pub struct Card {
    node: Rc<Node>,
}

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.node.as_fd()
    }
}

impl Card {
    pub fn open(path: &Path) -> Result<Self> {
        let node = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|source| Error::Open {
                path: path.to_path_buf(),
                source,
            })?;

        Ok(Self::given(path, node.into()))
    }

    pub fn given(path: &Path, fd: OwnedFd) -> Self {
        Self {
            node: Rc::new(Node {
                path: path.to_path_buf(),
                fd,
            }),
        }
    }

    pub fn number(&self) -> Result<DeviceNumber> {
        let told = fstat(&self.node.fd).map_err(|errno| Error::Open {
            path: self.node.path.clone(),
            source: errno.into(),
        })?;

        Ok(DeviceNumber {
            major: major(told.st_rdev),
            minor: minor(told.st_rdev),
        })
    }

    pub fn timelines(&self) -> Result<Option<Timelines>> {
        Timelines::of(self)
    }

    pub fn connectors(&self) -> Result<Vec<Connector>> {
        const PROBES_THE_CABLE: bool = false;

        let failed = self.node.connectors_failed();

        self.node
            .resource_handles()
            .map_err(&failed)?
            .connectors()
            .iter()
            .map(|handle| {
                let info = self.node.get_connector(*handle, PROBES_THE_CABLE)?;
                let told = Properties::of(&self.node, *handle)?;

                self.described(&info, &told)
            })
            .collect::<io::Result<_>>()
            .map_err(failed)
    }

    pub fn outputs(&self, chosen: &dyn Fn(&Connector) -> Option<usize>) -> Result<Found> {
        for wanted in [ClientCapability::UniversalPlanes, ClientCapability::Atomic] {
            self.node
                .set_client_capability(wanted, true)
                .map_err(|source| Error::NotAtomic {
                    path: self.node.path.clone(),
                    source,
                })?;
        }

        self.found_outputs(chosen)
            .map_err(self.node.connectors_failed())
    }

    pub fn clear_for(&self, outputs: &[&Output]) -> Result<()> {
        clear_for(&self.node, outputs)
    }

    pub fn flips(&self) -> Result<Vec<Flip>> {
        let events = match self.node.receive_events() {
            Ok(events) => events,
            Err(source) if source.kind() == io::ErrorKind::WouldBlock => return Ok(Vec::new()),

            Err(source) => {
                return Err(Error::Flips {
                    path: self.node.path.clone(),
                    source,
                });
            }
        };

        Ok(events
            .filter_map(|event| match event {
                Event::PageFlip(flip) => Some(Flip {
                    crtc: flip.crtc,
                    at: flip.duration,
                }),
                _ => None,
            })
            .collect())
    }

    fn found_outputs(&self, chosen: &dyn Fn(&Connector) -> Option<usize>) -> io::Result<Found> {
        let handles = self.node.resource_handles()?;
        let crtcs = handles.crtcs();
        let (lit, dark): (Vec<_>, Vec<_>) = self
            .screens(&handles)?
            .into_iter()
            .map(|screen| (chosen(&screen.connector), screen))
            .partition(|(mode, _)| mode.is_some());
        let mut dark: Vec<Connector> = dark
            .into_iter()
            .map(|(_, screen)| screen.connector)
            .collect();
        let (modes, screens): (Vec<_>, Vec<_>) = lit.into_iter().unzip();
        let possible: Vec<_> = screens
            .iter()
            .map(|screen| screen.possible.clone())
            .collect();

        let mut planes = self.planes(&handles, PlaneType::Primary)?;
        let mut pointers = self.planes(&handles, PlaneType::Cursor)?;
        let mut outputs = Vec::new();
        let at_once = self
            .node
            .get_driver_capability(DriverCapability::AtomicASyncPageFlip)
            .is_ok_and(|takes| takes != NOTHING);

        for ((screen, mode), place) in screens.into_iter().zip(modes).zip(paired(&possible)) {
            let mode = mode.and_then(|at| Some((at, screen.info.modes().get(at)?)));
            let crtc = place.map(|place| crtcs[place]);
            let plane = planes
                .iter()
                .position(|(_, lies_on)| crtc.is_some_and(|crtc| lies_on.contains(&crtc)));

            let (Some((at, mode)), Some(crtc), Some(plane)) = (mode, crtc, plane) else {
                dark.push(screen.connector);
                continue;
            };
            let (plane, _) = planes.swap_remove(plane);
            let pointer = pointers
                .iter()
                .position(|(_, lies_on)| lies_on.contains(&crtc))
                .map(|at| pointers.swap_remove(at).0);

            outputs.push(Output::on(
                &self.node,
                Route {
                    connector: screen.info.handle(),
                    crtc,
                    plane,
                },
                screen.connector,
                (at, mode),
                Read {
                    usually: self.layouts_of(plane, DmaBuf::XRGB8888)?,
                    deeply: self
                        .layouts_of(plane, DmaBuf::XRGB2101010)?
                        .unwrap_or_default(),
                    as_they_are: self.taken_as_they_are_by(plane)?,
                    at_once,
                },
                pointer.map(|plane| self.pointer_on(plane)).transpose()?,
            )?);
        }

        Ok(Found { outputs, dark })
    }

    fn screens(&self, handles: &drm::control::ResourceHandles) -> io::Result<Vec<Screen>> {
        const PROBES_THE_CABLE: bool = true;

        let mut screens = Vec::new();

        for handle in handles.connectors() {
            let info = self.node.get_connector(*handle, PROBES_THE_CABLE)?;
            let told = Properties::of(&self.node, *handle)?;

            if info.state() != connector::State::Connected || told.value("non-desktop") != NOTHING {
                continue;
            }

            let mut reachable = Vec::new();

            for encoder in info.encoders() {
                let encoder = self.node.get_encoder(*encoder)?;

                reachable.extend(handles.filter_crtcs(encoder.possible_crtcs()));
            }

            let lit = told.value("CRTC_ID");
            let mut possible: Vec<usize> = (0..handles.crtcs().len())
                .filter(|place| reachable.contains(&handles.crtcs()[*place]))
                .collect();

            possible.sort_by_key(|place| u64::from(u32::from(handles.crtcs()[*place])) != lit);

            screens.push(Screen {
                connector: self.described(&info, &told)?,
                info,
                possible,
            });
        }

        Ok(screens)
    }

    fn pointer_on(&self, plane: plane::Handle) -> io::Result<PointerPlane> {
        const USUAL: u64 = 64;

        let length = |capability| {
            let told = self
                .node
                .get_driver_capability(capability)
                .ok()
                .filter(|length| *length != NOTHING)
                .unwrap_or(USUAL);

            i32::try_from(told).unwrap_or(i32::MAX)
        };

        Ok(PointerPlane {
            plane,
            told: Properties::of(&self.node, plane)?,
            size: Size {
                width: length(DriverCapability::CursorWidth),
                height: length(DriverCapability::CursorHeight),
            },
            layouts: self.layouts_of(plane, DmaBuf::ARGB8888)?,
        })
    }

    fn planes(
        &self,
        handles: &drm::control::ResourceHandles,
        wanted: PlaneType,
    ) -> io::Result<Vec<(plane::Handle, Vec<crtc::Handle>)>> {
        let mut found = Vec::new();

        for plane in self.node.plane_handles()? {
            let kind = Properties::of(&self.node, plane)?.value("type");

            if kind == wanted as u64 {
                let lies_on = self.node.get_plane(plane)?.possible_crtcs();

                found.push((plane, handles.filter_crtcs(lies_on)));
            }
        }

        Ok(found)
    }

    fn taken_as_they_are_by(&self, plane: plane::Handle) -> io::Result<Vec<(u32, u64)>> {
        const FORMATS: [u32; 6] = [
            DmaBuf::XRGB8888,
            DmaBuf::XBGR8888,
            DmaBuf::XRGB2101010,
            DmaBuf::XBGR2101010,
            DmaBuf::XRGB16161616F,
            DmaBuf::XBGR16161616F,
        ];

        let mut taken = Vec::new();

        for format in FORMATS {
            let Some(layouts) = self.layouts_of(plane, format)? else {
                return Ok(vec![(DmaBuf::XRGB8888, DmaBuf::LINEAR)]);
            };

            taken.extend(layouts.into_iter().map(|modifier| (format, modifier)));
        }

        Ok(taken)
    }

    fn layouts_of(&self, plane: plane::Handle, format: u32) -> io::Result<Option<Vec<u64>>> {
        let takes_modifiers = self
            .node
            .get_driver_capability(DriverCapability::AddFB2Modifiers)
            .is_ok_and(|takes| takes != NOTHING);
        let told = Properties::of(&self.node, plane)?.value("IN_FORMATS");

        if !takes_modifiers || told == NOTHING {
            return Ok(None);
        }

        let blob = self.node.get_property_blob(told)?;

        Ok(modifiers_of(format, &blob))
    }

    fn described(&self, info: &connector::Info, told: &Properties) -> io::Result<Connector> {
        let edid = match told.value("EDID") {
            NOTHING => None,
            blob => Some(self.node.get_property_blob(blob)?),
        };

        Ok(Connector {
            name: info.to_string(),
            is_connected: info.state() == connector::State::Connected,
            modes: info.modes().iter().map(Mode::of).collect(),
            edid,
            millimetres: info
                .size()
                .map_or_else(Size::default, |(width, height)| Size {
                    width: i32::try_from(width).unwrap_or_default(),
                    height: i32::try_from(height).unwrap_or_default(),
                }),
            has_variable_refresh: told.value("vrr_capable") != NOTHING,
        })
    }
}

pub fn cards() -> Result<Vec<PathBuf>> {
    let listing = |source| Error::Listing {
        path: PathBuf::from(FOLDER),
        source,
    };
    let mut found = Vec::new();

    for entry in fs::read_dir(FOLDER).map_err(listing)? {
        let entry = entry.map_err(listing)?;

        if is_primary_node(&entry.file_name().to_string_lossy()) {
            found.push(entry.path());
        }
    }

    found.sort();
    Ok(found)
}

fn period_of(mode: &drm::control::Mode) -> Duration {
    const NANOS_OF_A_KILOHERTZ: u64 = 1_000_000;

    let pixels = u64::from(mode.hsync().2) * u64::from(mode.vsync().2);
    let scans = u64::from(mode.vscan().max(1));
    let doubled = if mode.flags().contains(ModeFlags::DBLSCAN) {
        2
    } else {
        1
    };
    let halved = if mode.flags().contains(ModeFlags::INTERLACE) {
        2
    } else {
        1
    };

    (pixels * scans * doubled * NANOS_OF_A_KILOHERTZ)
        .checked_div(u64::from(mode.clock()) * halved)
        .map_or(Duration::ZERO, Duration::from_nanos)
}

fn is_primary_node(name: &str) -> bool {
    name.strip_prefix(PRIMARY_NODE).is_some_and(|number| {
        !number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::is_primary_node;

    #[test]
    fn only_a_primary_node_shows_pictures() {
        assert!(is_primary_node("card0"));
        assert!(is_primary_node("card12"));

        assert!(!is_primary_node("renderD128"));
        assert!(!is_primary_node("card"));
        assert!(!is_primary_node("by-path"));
    }
}
