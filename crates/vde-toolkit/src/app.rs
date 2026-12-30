use vde_config::Settings;
use vde_render::Renderer;
use vde_wayland::Wire;

use crate::{
    element::Element,
    error::{Error, Result},
};

pub trait App {
    type Message;

    fn title(&self) -> String;

    fn view(&self) -> Element<Self::Message>;

    fn update(&mut self, message: Self::Message);
}

pub fn run<A: App>(app: A) -> Result<()> {
    let _settings = Settings::load()?;
    let wire = Wire::reached()?;
    let missing = wire.missing();

    if !missing.is_empty() {
        return Err(Error::CompositorLacks { missing });
    }

    let _renderer = Renderer::open(None)?;

    Err(Error::NoWindowsYet { title: app.title() })
}
