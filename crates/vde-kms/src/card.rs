use std::{
    fs::{self, File, OpenOptions},
    io,
    os::fd::{AsFd, BorrowedFd},
    path::{Path, PathBuf},
};

use drm::control::{
    Device as ControlDevice,
    connector::{Handle, State},
};

use crate::error::{Error, Result};

const FOLDER: &str = "/dev/dri";
const PRIMARY_NODE: &str = "card";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u16,
    pub height: u16,
    pub hertz: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connector {
    pub name: String,
    pub is_connected: bool,
    pub modes: Vec<Mode>,
    pub edid: Option<Vec<u8>>,
    pub has_variable_refresh: bool,
}

#[derive(Default)]
struct Told {
    edid: Option<Vec<u8>>,
    has_variable_refresh: bool,
}

pub struct Card {
    path: PathBuf,
    node: File,
}

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.node.as_fd()
    }
}

impl drm::Device for Card {}

impl ControlDevice for Card {}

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

        Ok(Self {
            path: path.to_path_buf(),
            node,
        })
    }

    pub fn connectors(&self) -> Result<Vec<Connector>> {
        self.asked().map_err(|source| Error::Connectors {
            path: self.path.clone(),
            source,
        })
    }

    fn asked(&self) -> io::Result<Vec<Connector>> {
        const PROBES_THE_CABLE: bool = false;

        self.resource_handles()?
            .connectors()
            .iter()
            .map(|handle| {
                let found = self.get_connector(*handle, PROBES_THE_CABLE)?;
                let told = self.told_by(*handle)?;

                Ok(Connector {
                    name: found.to_string(),
                    is_connected: found.state() == State::Connected,
                    modes: found
                        .modes()
                        .iter()
                        .map(|mode| Mode {
                            width: mode.size().0,
                            height: mode.size().1,
                            hertz: mode.vrefresh(),
                        })
                        .collect(),
                    edid: told.edid,
                    has_variable_refresh: told.has_variable_refresh,
                })
            })
            .collect()
    }

    fn told_by(&self, connector: Handle) -> io::Result<Told> {
        const NO_BLOB: u64 = 0;

        let mut told = Told::default();

        for (property, value) in &self.get_properties(connector)? {
            match self.get_property(*property)?.name().to_bytes() {
                b"EDID" if *value != NO_BLOB => {
                    told.edid = Some(self.get_property_blob(*value)?);
                }

                b"vrr_capable" => told.has_variable_refresh = *value != 0,
                _ => {}
            }
        }

        Ok(told)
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
