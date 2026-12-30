use vde_vk::{Adapter, Instance, Kind};

use crate::error::{Error, Result};

pub struct Renderer {
    adapter: Adapter,
}

impl Renderer {
    pub fn open() -> Result<Self> {
        let adapters = Instance::open()?.adapters()?;
        let found = adapters.len();

        preferred(adapters)
            .map(|adapter| Self { adapter })
            .ok_or(Error::NoAdapter { found })
    }

    pub const fn adapter(&self) -> &Adapter {
        &self.adapter
    }
}

fn preferred(adapters: Vec<Adapter>) -> Option<Adapter> {
    adapters
        .into_iter()
        .filter(Adapter::can_draw_the_desktop)
        .min_by_key(|adapter| woken_last(adapter.kind))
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
    use vde_vk::{Adapter, BASELINE, Extension, Kind};

    use super::preferred;

    fn adapter(kind: Kind, missing: Vec<Extension>) -> Adapter {
        Adapter {
            name: format!("{kind:?}"),
            kind,
            version: BASELINE,
            missing,
        }
    }

    #[test]
    fn the_adapter_that_wakes_least_is_preferred_among_those_that_can_draw() {
        let discrete = adapter(Kind::Discrete, Vec::new());
        let integrated = adapter(Kind::Integrated, Vec::new());
        let lacking = adapter(Kind::Integrated, vec![Extension::DmaBuf]);

        assert_eq!(
            preferred(vec![discrete.clone(), integrated.clone()]),
            Some(integrated)
        );
        assert_eq!(
            preferred(vec![lacking.clone(), discrete.clone()]),
            Some(discrete)
        );
        assert_eq!(preferred(vec![lacking]), None);
    }
}
