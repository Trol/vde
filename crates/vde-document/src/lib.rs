mod document;
mod format;
mod needle;
mod rope;
mod rows;
mod span;
mod walking;

pub use crate::{
    document::{Action, Document, Selection, Snapshot},
    format::{Encoding, Ending, Error, Format, Result, decoded, encoded},
    needle::{Needle, Tally},
    rope::Rope,
    rows::{Row, Rows},
    span::{TAB, advanced},
};
