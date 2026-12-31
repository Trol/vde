use std::{rc::Rc, sync::Arc, thread, time::Duration};

use vde_color::Display;
use vde_core::{DeviceNumber, DmaBuf, Layout, Size};
use vde_vk::{Adapter, Depth, Device, Instance, Kind, Onto, Paper, Pipelines};

use crate::{
    canvas::Canvas,
    error::{Error, Result},
    letters::Letters,
    picture::Picture,
    pictures::Pictures,
};

pub struct Renderer {
    adapter: Adapter,
    device: Device,
    letters: Rc<Letters>,
    pictures: Rc<Pictures>,
    pipelines: Rc<Pipelines>,
}

impl Renderer {
    pub fn open(card: Option<DeviceNumber>) -> Result<Self> {
        let instance = Instance::open()?;
        let adapters = instance.adapters()?;
        let found = adapters.len();

        let adapter = preferred(adapters, card).ok_or(Error::NoAdapter { found })?;
        let device = instance.device(&adapter)?;

        let pipelines = Pipelines::new(&device)?;

        Ok(Self {
            pictures: Rc::new(Pictures::new(Rc::clone(&pipelines))),
            letters: Rc::new(Letters::new(Rc::clone(&pipelines))),
            pipelines,
            adapter,
            device,
        })
    }

    pub fn opened_anew(&self, card: Option<DeviceNumber>) -> Result<Self> {
        const TRIES: u32 = 25;
        const BETWEEN_TRIES: Duration = Duration::from_millis(200);

        let mut opened = Self::open(card);

        for _ in 1..TRIES {
            if opened
                .as_ref()
                .is_ok_and(|opened| is_of(&opened.adapter, card))
            {
                break;
            }

            thread::sleep(BETWEEN_TRIES);
            opened = Self::open(card);
        }

        let opened = opened?;
        let letters = Letters::of(
            Arc::clone(self.letters.fonts()),
            Rc::clone(&opened.pipelines),
        );

        Ok(Self {
            letters: Rc::new(letters),
            ..opened
        })
    }

    pub const fn adapter(&self) -> &Adapter {
        &self.adapter
    }

    pub fn modifiers(&self, size: Size) -> Result<Vec<u64>> {
        Ok(self.device.modifiers(size, Depth::Eight)?)
    }

    pub fn letters(&self) -> &Letters {
        &self.letters
    }

    pub fn picture(&self, size: Size, has_alpha: bool) -> Result<Picture> {
        Picture::new(&self.pipelines, size, has_alpha)
    }

    pub fn layouts(&self) -> Vec<Layout> {
        self.device.layouts()
    }

    pub fn imported(&self, memory: &DmaBuf) -> Result<Picture> {
        Picture::over(&self.pipelines, memory)
    }

    pub fn layouts_to_draw_on(&self) -> Vec<Layout> {
        self.device.layouts_to_draw_on()
    }

    pub fn paper(&self, memory: &DmaBuf) -> Result<Rc<Paper>> {
        Ok(Paper::over(&self.pipelines, memory)?)
    }

    pub fn canvas(&self, size: Size, modifiers: &[u64], display: &Display) -> Result<Canvas> {
        self.canvas_onto(Onto::plain(size), modifiers, display)
    }

    pub fn canvas_onto(&self, onto: Onto, modifiers: &[u64], display: &Display) -> Result<Canvas> {
        Canvas::new(
            &self.pipelines,
            &self.letters,
            &self.pictures,
            onto,
            modifiers,
            display,
        )
    }
}

pub fn preferred(adapters: Vec<Adapter>, card: Option<DeviceNumber>) -> Option<Adapter> {
    adapters
        .into_iter()
        .filter(Adapter::can_draw_the_desktop)
        .min_by_key(|adapter| (!is_of(adapter, card), woken_last(adapter.kind)))
}

fn is_of(adapter: &Adapter, card: Option<DeviceNumber>) -> bool {
    card.is_none() || adapter.card == card || adapter.render == card
}

const fn woken_last(kind: Kind) -> u8 {
    match kind {
        Kind::Integrated => 0,
        Kind::Virtual => 1,
        Kind::Other => 2,
        Kind::Discrete => 3,
        Kind::Software => 4,
    }
}

#[cfg(test)]
mod tests {
    use vde_core::DeviceNumber;
    use vde_vk::{Adapter, BASELINE, Extension, Kind};

    use super::preferred;

    fn adapter(kind: Kind, missing: Vec<Extension>) -> Adapter {
        Adapter {
            name: format!("{kind:?}"),
            kind,
            version: BASELINE,
            missing,
            uuid: [0; 16],
            card: None,
            render: None,
            driver: String::new(),
        }
    }

    #[test]
    fn the_adapter_that_wakes_least_is_preferred_among_those_that_can_draw() {
        let discrete = adapter(Kind::Discrete, Vec::new());
        let integrated = adapter(Kind::Integrated, Vec::new());
        let lacking = adapter(Kind::Integrated, vec![Extension::DmaBuf]);

        assert_eq!(
            preferred(vec![discrete.clone(), integrated.clone()], None),
            Some(integrated)
        );
        assert_eq!(
            preferred(vec![lacking.clone(), discrete.clone()], None),
            Some(discrete)
        );
        assert_eq!(preferred(vec![lacking], None), None);
    }

    #[test]
    fn a_card_is_drawn_for_by_its_own_gpu_when_it_can() {
        let card = Some(DeviceNumber {
            major: 226,
            minor: 1,
        });
        let integrated = adapter(Kind::Integrated, Vec::new());
        let beside_the_screen = Adapter {
            card,
            ..adapter(Kind::Discrete, Vec::new())
        };
        let lacking = Adapter {
            missing: vec![Extension::DmaBuf],
            ..beside_the_screen.clone()
        };

        assert_eq!(
            preferred(vec![integrated.clone(), beside_the_screen.clone()], card),
            Some(beside_the_screen)
        );
        assert_eq!(
            preferred(vec![integrated.clone(), lacking], card),
            Some(integrated)
        );
    }
}
