use std::{cell::RefCell, collections::HashMap, rc::Rc};

use vde_core::{Picture as Pixels, Pixels as Raw};
use vde_vk::Pipelines;
use vde_widgets::Shape;

use crate::{
    error::Result,
    picture::Picture,
    scene::{Item, Scene},
};

pub struct Pictures {
    sent: RefCell<HashMap<usize, (Pixels, Picture)>>,
    pipelines: Rc<Pipelines>,
}

impl Pictures {
    pub fn new(pipelines: Rc<Pipelines>) -> Self {
        Self {
            sent: RefCell::default(),
            pipelines,
        }
    }

    pub fn of(&self, scene: &Scene) -> Result<HashMap<usize, Picture>> {
        let mut sent = self.sent.borrow_mut();
        let mut shown = HashMap::new();

        sent.retain(|_, (pixels, _)| pixels.is_used_elsewhere());

        for item in scene.items() {
            let Item::Sketched(sketched) = item else {
                continue;
            };

            for shape in &sketched.shapes {
                let Shape::Picture {
                    picture: pixels, ..
                } = shape
                else {
                    continue;
                };
                let number = pixels.number();

                if pixels.size.width <= 0 || pixels.size.height <= 0 {
                    continue;
                }

                if let Some((_, known)) = sent.get(&number) {
                    shown.insert(number, known.clone());
                    continue;
                }

                let made = Picture::new(&self.pipelines, pixels.size, true)?;
                let stride = pixels.size.width.unsigned_abs() * Raw::BYTES_OF_ONE as u32;

                made.fill(stride, |room| {
                    room.copy_from_slice(&pixels.bytes);
                    Ok(())
                })?;
                sent.insert(number, (pixels.clone(), made.clone()));
                shown.insert(number, made);
            }
        }

        Ok(shown)
    }
}
