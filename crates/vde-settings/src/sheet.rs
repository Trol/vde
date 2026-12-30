pub use vde_toolkit::sheet::{
    Change, Lens, MARKED, POINTS, Reach, field, heading, search, ticked, to_choose_from,
};

use crate::Message;

pub type Row = vde_toolkit::sheet::Row<Message>;
pub type Body = vde_toolkit::sheet::Body<Message>;
pub type Group = vde_toolkit::sheet::Group<Message>;
pub type Sheet = vde_toolkit::sheet::Sheet<Message>;

impl From<Change> for Message {
    fn from(change: Change) -> Self {
        Self::Change(change)
    }
}
