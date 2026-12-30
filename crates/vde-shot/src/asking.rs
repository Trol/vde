use std::path::{Path, PathBuf};

use vde_words::common;
use vde_work::{Asked, Choosing, Rule, Sort, Wanted, name_of};

use crate::{
    error::{Error, Result},
    words,
};

pub fn beside(path: &Path) -> Choosing {
    let name = Path::new(&name_of(path))
        .with_extension("png")
        .display()
        .to_string();

    Choosing {
        title: words::save_the_picture_as().to_owned(),
        accept: Some(common::save().to_owned()),
        wanted: Wanted::ANewFile { name },
        folder: path.parent().map(Path::to_path_buf),
        sorts: vec![Sort {
            name: words::png_pictures().to_owned(),
            rules: vec![Rule::Named("*.png".to_owned())],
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
