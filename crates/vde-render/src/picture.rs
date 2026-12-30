use std::{any::Any, io, ops::Range, rc::Rc};

use vde_core::{DmaBuf, Size};
use vde_vk::{Pipelines, Texture};

use crate::error::Result;

#[derive(Clone, Debug)]
pub struct Picture {
    pub(crate) texture: Rc<Texture>,
    pub(crate) lent: Option<Rc<dyn Any>>,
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
            lent: None,
        })
    }

    pub(crate) fn over(pipelines: &Rc<Pipelines>, memory: &DmaBuf) -> Result<Self> {
        Ok(Self {
            texture: Rc::new(Texture::over(pipelines, memory)?),
            lent: None,
        })
    }

    pub fn lent_by(&self, lender: Rc<dyn Any>) -> Self {
        Self {
            texture: Rc::clone(&self.texture),
            lent: Some(lender),
        }
    }

    pub fn fill(&self, stride: u32, read: impl FnOnce(&mut [u8]) -> io::Result<()>) -> Result<()> {
        Ok(self.texture.fill(stride, read)?)
    }

    pub fn fill_rows(
        &self,
        stride: u32,
        rows: Range<u32>,
        read: impl FnOnce(Range<u32>, &mut [u8]) -> io::Result<()>,
    ) -> Result<()> {
        Ok(self.texture.fill_rows(stride, rows, read)?)
    }
}
