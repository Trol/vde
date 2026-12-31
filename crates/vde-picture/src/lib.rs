mod bands;
mod bounds;
mod colour;
mod cutting;
mod error;
mod exposed;
mod look;
#[cfg(test)]
mod made;
mod moving;
mod outside;
mod parts;
mod preview;
mod raw;
mod read;
mod round;
mod shot;
mod turn;
mod turning;
mod written;

pub use crate::{
    cutting::{Coding, Grid, cut_out},
    error::{Error, Result},
    look::{Looked, look},
    moving::{Frame, Moving},
    outside::{
        Cut, first_preview, made_small, made_small_outside, makes_pictures_small, preview,
        preview_of,
    },
    parts::said_in_a_png,
    preview::Small,
    read::{decoded, opened, read},
    round::round,
    shot::{Shot, Taken, shot, shot_in},
    turn::Side,
    turning::turn_the_file,
    written::{Format, write_a_png, write_an_opaque_png},
};
