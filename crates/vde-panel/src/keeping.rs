use std::{
    collections::HashMap,
    fs::{self, File},
    io,
    path::Path,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use vde_core::Picture;
use vde_picture::write_a_png;
use vde_toolkit::config::SeenIcon;

type Here = Vec<(SeenIcon, Option<Picture>)>;

#[derive(Default)]
pub struct Keeping {
    asks: Option<Sender<Here>>,
    kept_with_a_picture: HashMap<String, bool>,
}

impl Keeping {
    pub fn keep(&mut self, here: Here) {
        if !self.learns_from(&here) || cfg!(test) {
            return;
        }

        let asks = self.asks.get_or_insert_with(|| {
            let (asks, asked) = channel();

            thread::spawn(move || write_as_asked(&asked));
            asks
        });
        let _ = asks.send(here);
    }

    fn learns_from(&mut self, here: &Here) -> bool {
        let mut has_learned = false;

        for (seen, picture) in here {
            let had = self.kept_with_a_picture.get(&seen.id).copied();

            if had.is_none() || had == Some(false) && picture.is_some() {
                self.kept_with_a_picture
                    .insert(seen.id.clone(), picture.is_some());
                has_learned = true;
            }
        }

        has_learned
    }
}

fn write_as_asked(asked: &Receiver<Here>) {
    for here in asked {
        let Some(list) = SeenIcon::place() else {
            return;
        };

        if let Err(error) = written(&list, &here) {
            eprintln!("vde-panel: the icons on the taskbar are not remembered: {error}");
        }
    }
}

fn written(list: &Path, here: &Here) -> io::Result<()> {
    if let Some(folder) = list.parent() {
        fs::create_dir_all(folder)?;
    }

    for (seen, picture) in here {
        if let Some(picture) = picture {
            write_a_png(
                picture,
                File::create(SeenIcon::picture_beside(list, &seen.id))?,
            )?;
        }
    }

    let seen: Vec<SeenIcon> = here.iter().map(|(seen, _)| seen.clone()).collect();

    SeenIcon::remember_at(list, &seen)
}

#[cfg(test)]
mod tests {
    use vde_core::{Picture, Pixels, Size};
    use vde_toolkit::config::SeenIcon;

    use super::Keeping;

    #[test]
    fn a_program_is_written_down_once_and_again_once_its_picture_came() {
        let mut keeping = Keeping::default();
        let picture = Picture::from(Pixels::clear(Size {
            width: 1,
            height: 1,
        }));
        let chat = |name: &str, picture: Option<&Picture>| {
            let seen = SeenIcon {
                id: "chat".to_owned(),
                name: name.to_owned(),
            };

            vec![(seen, picture.cloned())]
        };

        assert!(keeping.learns_from(&chat("Parley", None)));
        assert!(!keeping.learns_from(&chat("Parley, 2 new", None)));
        assert!(keeping.learns_from(&chat("Parley", Some(&picture))));
        assert!(!keeping.learns_from(&chat("Parley", Some(&picture))));
        assert!(!keeping.learns_from(&chat("Parley", None)));
    }
}
