use std::fmt;

use crate::{Language, numbers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Count(u64);

impl Count {
    pub const fn is(self, count: u64) -> bool {
        self.0 == count
    }

    pub fn takes(self, form: Form, language: Language) -> bool {
        language.form(self.0) == form
    }
}

impl fmt::Display for Count {
    fn fmt(&self, on: &mut fmt::Formatter<'_>) -> fmt::Result {
        on.write_str(&numbers().whole(self.0))
    }
}

impl From<u64> for Count {
    fn from(count: u64) -> Self {
        Self(count)
    }
}

impl From<usize> for Count {
    fn from(count: usize) -> Self {
        Self(count as u64)
    }
}

impl From<u32> for Count {
    fn from(count: u32) -> Self {
        Self(count.into())
    }
}

impl From<u16> for Count {
    fn from(count: u16) -> Self {
        Self(count.into())
    }
}

impl From<u8> for Count {
    fn from(count: u8) -> Self {
        Self(count.into())
    }
}

impl From<i32> for Count {
    fn from(count: i32) -> Self {
        Self(count.max(0).unsigned_abs().into())
    }
}

impl From<i64> for Count {
    fn from(count: i64) -> Self {
        Self(count.max(0).unsigned_abs())
    }
}
