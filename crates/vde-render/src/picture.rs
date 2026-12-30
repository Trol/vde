use std::{io, rc::Rc};

use vde_core::Size;
use vde_vk::{Pipelines, Texture};

use crate::error::Result;

#[derive(Clone, Debug)]
pub struct Picture {
    pub(crate) texture: Rc<Texture>,
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.texture, &other.texture)
    }
}

impl Eq for Picture {}

impl Picture {
    pub(crate) fn new(pipelines: &Rc<Pipelines>, size: Size, has_alpha: bool) -> Result<Self> {
        Ok(Self {
            texture: Rc::new(Texture::new(pipelines, size, has_alpha)?),
        })
    }

    pub fn fill(&self, stride: u32, read: impl FnOnce(&mut [u8]) -> io::Result<()>) -> Result<()> {
        Ok(self.texture.fill(stride, read)?)
    }
}
