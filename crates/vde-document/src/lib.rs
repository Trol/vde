mod document;
mod format;
mod manners;
mod needle;
mod rope;
mod rows;
mod span;
mod walking;

pub use crate::{
    document::{Action, Document, Selection, Snapshot},
    format::{Encoding, Ending, Error, Format, Result, decoded, encoded},
    manners::{Indentation, Manners},
    needle::{Needle, Tally},
    rope::Rope,
    rows::{Row, Rows},
    span::{TabStop, advanced},
};
