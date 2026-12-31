mod desktop;
mod popup;
mod spread;
mod standing;
mod tile;
mod window;

pub use crate::{
    desktop::{Desktop, Order, whole_within},
    popup::{Along, Rules, Toward},
    spread::spread,
    standing::{Beside, Stand, Standing, stood},
    tile::{NoTile, Span, Split, Step, Tile},
    window::{Placement, Window, WindowId},
};
