use std::path::{Path, PathBuf};

use vde_picture::Format;
use vde_words::common;
use vde_work::{Asked, Choosing, Rule, Sort, Wanted, name_of};

use crate::{
    error::{Error, Result},
    words,
};

pub fn beside(path: &Path) -> Choosing {
    let named = PathBuf::from(name_of(path));
    let name = match Format::of(&named) {
        Some(_) => named,
        None => named.with_extension(Format::Png.ending()),
    };

    Choosing {
        title: words::save_the_picture_as().to_owned(),
        accept: Some(common::save().to_owned()),
        wanted: Wanted::ANewFile {
            name: name.display().to_string(),
        },
        folder: path.parent().map(Path::to_path_buf),
        sorts: vec![Sort {
            name: words::pictures_it_can_save().to_owned(),
            rules: ["*.png", "*.jpg", "*.jpeg", "*.webp"]
                .map(|ending| Rule::Named(ending.to_owned()))
                .to_vec(),
        }],
        ..Choosing::default()
    }
}

pub fn chosen(choosing: &Choosing, asked: &Asked) -> Result<Option<PathBuf>> {
    let chosen = choosing
        .put(asked)
        .map_err(|source| Error::NotAsked { source })?;

    Ok(chosen.and_then(|chosen| chosen.paths.into_iter().next()))
}
