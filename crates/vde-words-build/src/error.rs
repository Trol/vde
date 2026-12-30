use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("OUT_DIR is not set, so this does not run in a build script")]
    NowhereToWrite,
    #[error("{} holds no en.ftl, which every other language is measured by", folder.display())]
    NoSource { folder: PathBuf },
    #[error("{} line {line} is not Fluent", path.display())]
    Unreadable { path: PathBuf, line: usize },
    #[error("{} has a comment, and code carries none", path.display())]
    Comment { path: PathBuf },
    #[error("{}: {message} is written twice", path.display())]
    Twice { path: PathBuf, message: String },
    #[error("{}: {message} says nothing", path.display())]
    Nothing { path: PathBuf, message: String },
    #[error("{}: {message} has attributes, which are not known here", path.display())]
    Attributes { path: PathBuf, message: String },
    #[error("{}: {message} uses a function, or a choice by something other than a variable", path.display())]
    Unknown { path: PathBuf, message: String },
    #[error("{}: {message} mentions {mentioned}, which is not there or leads back to itself", path.display())]
    NotThere {
        path: PathBuf,
        message: String,
        mentioned: String,
    },
    #[error("{}: {message} chooses by ${variable} as by a count, so its name has to be `count` or end in `-count`", path.display())]
    NotACount {
        path: PathBuf,
        message: String,
        variable: String,
    },
    #[error("{}: {message} chooses by the count ${variable} with `{key}`, which is no form of a count", path.display())]
    NoForm {
        path: PathBuf,
        message: String,
        variable: String,
        key: String,
    },
    #[error("{message} is a word of Rust, so it needs another name")]
    WordOfRust { message: String },
    #[error("{language}.ftl translates {message}, which en.ftl does not have")]
    NotInTheSource { language: String, message: String },
    #[error("{language}.ftl uses ${variable} in {message}, which en.ftl does not")]
    VariableNotInTheSource {
        language: String,
        message: String,
        variable: String,
    },
    #[error("{0}.ftl is of a language `vde_words::Language` does not know")]
    LanguageNotKnown(String),
}
