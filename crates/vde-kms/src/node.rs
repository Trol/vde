use std::{
    collections::HashMap,
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    path::PathBuf,
};

use drm::control::{
    AtomicCommitFlags, Device as ControlDevice, RawResourceHandle, ResourceHandle,
    atomic::AtomicModeReq, property,
};

use crate::error::{Error, Result};

pub(crate) const NOTHING: u64 = 0;

pub(crate) struct Node {
    pub path: PathBuf,
    pub fd: OwnedFd,
}

impl AsFd for Node {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl drm::Device for Node {}

impl ControlDevice for Node {}

impl Node {
    pub fn connectors_failed(&self) -> impl Fn(io::Error) -> Error {
        |source| Error::Connectors {
            path: self.path.clone(),
            source,
        }
    }

    pub fn commit(&self, flags: AtomicCommitFlags, request: AtomicModeReq) -> Result<()> {
        self.atomic_commit(flags, request)
            .map_err(|source| Error::Commit {
                path: self.path.clone(),
                source,
            })
    }
}

pub(crate) struct Properties {
    object: RawResourceHandle,
    known: HashMap<String, (property::Handle, u64)>,
}

impl Properties {
    pub fn of<H: ResourceHandle>(node: &Node, object: H) -> io::Result<Self> {
        let mut known = HashMap::new();

        for (property, value) in &node.get_properties(object)? {
            let told = node.get_property(*property)?;
            let name = told.name().to_string_lossy().into_owned();

            known.insert(name, (*property, *value));
        }

        Ok(Self {
            object: object.into(),
            known,
        })
    }

    pub fn value(&self, name: &str) -> u64 {
        self.known.get(name).map_or(NOTHING, |(_, value)| *value)
    }

    pub fn set(&self, request: &mut AtomicModeReq, values: &[(&'static str, u64)]) -> Result<()> {
        for (name, value) in values {
            let (property, _) = self.known.get(*name).ok_or(Error::NoProperty { name })?;

            request.add_raw_property(self.object, *property, *value);
        }

        Ok(())
    }

    pub fn set_if_known(&self, request: &mut AtomicModeReq, values: &[(&'static str, u64)]) {
        for (name, value) in values {
            if let Some((property, _)) = self.known.get(*name) {
                request.add_raw_property(self.object, *property, *value);
            }
        }
    }
}
