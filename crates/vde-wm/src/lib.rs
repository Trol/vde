mod desktop;
mod popup;
mod standing;
mod window;

pub use crate::{
    desktop::Desktop,
    popup::{Along, Rules, Toward},
    standing::{Beside, Stand, Standing, stood},
    window::{Placement, Window, WindowId},
};
