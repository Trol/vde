use vde_core::{DeviceNumber, DmaBuf, Size};
use vde_vk::{Depth, Device, Instance};

use crate::{
    error::{Error, Result},
    renderer::preferred,
};

pub struct Lender {
    device: Device,
}

impl Lender {
    pub fn open(card: Option<DeviceNumber>) -> Result<Self> {
        let instance = Instance::open()?;
        let adapters = instance.adapters()?;
        let found = adapters.len();

        let adapter = preferred(adapters, card).ok_or(Error::NoAdapter { found })?;

        Ok(Self {
            device: instance.device(&adapter)?,
        })
    }

    pub fn modifiers_of_one_plane(&self, size: Size) -> Result<Vec<u64>> {
        self.modifiers_of_one_plane_in(size, Depth::Eight)
    }

    pub fn modifiers_of_one_plane_in(&self, size: Size, depth: Depth) -> Result<Vec<u64>> {
        let layouts = self.device.layouts_to_draw_on();
        let code = depth.code();
        let mut modifiers = self.device.modifiers(size, depth)?;

        modifiers.retain(|modifier| {
            layouts.iter().any(|layout| {
                layout.format == code && layout.modifier == *modifier && layout.planes == 1
            })
        });
        Ok(modifiers)
    }

    pub fn lend(&self, size: Size, modifiers: &[u64]) -> Result<DmaBuf> {
        self.lend_in(size, Depth::Eight, modifiers)
    }

    pub fn lend_in(&self, size: Size, depth: Depth, modifiers: &[u64]) -> Result<DmaBuf> {
        Ok(self.device.lent(size, depth, modifiers)?)
    }
}
