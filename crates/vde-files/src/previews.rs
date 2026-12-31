use std::{fs, path::Path};

use vde_core::{Picture, Pixels};
use vde_work::{Document, pictures_kept_by_others};

const MOST_READ_FAR_AWAY: u64 = 4 << 20;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Source {
    Itself,
    Within(Document),
    AnotherProgram,
}

impl Source {
    pub fn of(kind: &str) -> Option<Self> {
        if kind.starts_with("image/") {
            Some(Self::Itself)
        } else if kind.starts_with("video/") || kind == "application/pdf" {
            Some(Self::AnotherProgram)
        } else {
            Document::of_kind(kind).map(Self::Within)
        }
    }

    pub fn first_preview_of(
        self,
        path: &Path,
        side: u32,
        is_far_away: impl Fn(&Path) -> bool,
    ) -> Option<Picture> {
        (self == Self::Itself && !is_far_away(path))
            .then(|| vde_picture::first_preview(path, side).ok())?
            .map(Into::into)
    }

    pub fn preview_of(
        self,
        path: &Path,
        changed: i64,
        side: u32,
        is_far_away: impl Fn(&Path) -> bool,
    ) -> Option<Picture> {
        let kept = || kept_by_another(&pictures_kept_by_others(path, side), changed, side);

        let pixels = match self {
            Self::Itself => vde_picture::preview(path, side, is_far_away(path)).ok(),
            Self::AnotherProgram => kept(),

            Self::Within(document) => kept().or_else(|| {
                let (file, length) = vde_picture::opened(path).ok()?;

                if length > MOST_READ_FAR_AWAY && is_far_away(path) {
                    return None;
                }

                vde_picture::preview_of(&document.picture(file)?, path, side).ok()
            }),
        };

        pixels.map(Into::into)
    }
}

fn kept_by_another(places: &[impl AsRef<Path>], changed: i64, side: u32) -> Option<Pixels> {
    const WHEN: &str = "Thumb::MTime";
    const MOST: u64 = 16 << 20;

    places.iter().map(AsRef::as_ref).find_map(|place| {
        let bytes = fs::metadata(place)
            .ok()
            .filter(|about| about.is_file() && about.len() <= MOST)
            .and_then(|_| fs::read(place).ok())?;
        let when = vde_picture::said_in_a_png(&bytes, WHEN)?;
        let is_of_now = when.split('.').next()?.parse() == Ok(changed);

        is_of_now
            .then(|| vde_picture::preview_of(&bytes, place, side).ok())
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        fs::{self, File},
        path::Path,
        process,
    };

    use vde_core::{Pixels, Size};

    use super::{Source, kept_by_another};

    fn noise(side: i32) -> Pixels {
        let mut state = 1_u32;
        let mut pixels = Pixels::clear(Size {
            width: side,
            height: side,
        });

        for byte in &mut pixels.bytes {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (state >> 24) as u8;
        }

        pixels
    }

    #[test]
    fn a_large_picture_that_lies_far_away_is_not_read_for_a_preview() {
        let folder = env::temp_dir().join(format!("vde-files-far-{}", process::id()));
        let (small, large) = (folder.join("small.png"), folder.join("large.png"));

        fs::create_dir_all(&folder).unwrap();

        for (path, side) in [(&small, 16), (&large, 1200)] {
            vde_picture::write_a_png(&noise(side), File::create(path).unwrap()).unwrap();
        }

        assert!(fs::metadata(&large).unwrap().len() > 4 << 20);

        let (near, far) = (|_: &Path| false, |_: &Path| true);

        assert!(Source::Itself.preview_of(&large, 0, 32, near).is_some());
        assert!(Source::Itself.preview_of(&large, 0, 32, far).is_none());
        assert!(Source::Itself.preview_of(&small, 0, 32, far).is_some());

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_picture_another_program_kept_is_shown_only_while_the_file_is_as_it_was() {
        const CHUNK: &[u8] = b"\0\0\0\x0ftEXtThumb::MTime\x0077\xdb\xa1\x08\x32";

        let folder = env::temp_dir().join(format!("vde-files-kept-{}", process::id()));
        let place = folder.join("kept.png");
        let mut written = Vec::new();

        fs::create_dir_all(&folder).unwrap();
        vde_picture::write_a_png(&noise(16), &mut written).unwrap();

        let after_the_head = 33;

        written.splice(after_the_head..after_the_head, CHUNK.iter().copied());
        fs::write(&place, written).unwrap();

        let missing = folder.join("missing.png");
        let places = [missing.as_path(), place.as_path()];

        assert_eq!(kept_by_another(&places, 77, 8).unwrap().size.width, 8);
        assert!(kept_by_another(&places, 78, 8).is_none());

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn films_and_documents_have_previews_and_songs_have_none() {
        for kind in [
            "image/png",
            "video/mp4",
            "application/pdf",
            "application/vnd.oasis.opendocument.text",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "application/epub+zip",
        ] {
            assert!(Source::of(kind).is_some(), "{kind}");
        }

        for kind in ["audio/flac", "text/plain", "application/zip"] {
            assert_eq!(Source::of(kind), None);
        }
    }
}
