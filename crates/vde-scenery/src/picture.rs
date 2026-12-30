use std::{path::PathBuf, sync::Arc, thread};

use parking_lot::Mutex;
use vde_core::{Picture, Pixels, Rgb, Size};
use vde_toolkit::{
    config::{Fitting, Painted},
    theme::most_seen_in,
    widgets::Rect,
};

use crate::painted::painted_as;

#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    Whole(Picture),
    NotYet,
    Broken,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    File(PathBuf, Fitting),
    Painted(Painted),
}

struct Wall {
    size: Size,
    seen: Seen,
    accent: Option<Rgb>,
}

#[derive(Clone)]
pub struct Hung {
    source: Source,
    wall: Arc<Mutex<Wall>>,
    tells: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl Hung {
    pub fn from(source: Source, tells: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self {
            source,
            wall: Arc::new(Mutex::new(Wall {
                size: Size::default(),
                seen: Seen::NotYet,
                accent: None,
            })),
            tells: Arc::new(tells),
        }
    }

    pub fn seen(&self, screen: Rect) -> Seen {
        let size = Size {
            width: screen.width.round() as i32,
            height: screen.height.round() as i32,
        };
        let mut wall = self.wall.lock();

        if wall.size != size {
            wall.size = size;
            self.fetch(size);
        }

        wall.seen.clone()
    }

    pub fn accent(&self) -> Option<Rgb> {
        self.wall.lock().accent
    }

    fn fetch(&self, size: Size) {
        let hung = self.clone();

        thread::spawn(move || {
            let longest = size.width.max(size.height).unsigned_abs();
            let (seen, accent) = match &hung.source {
                Source::Painted(painted) => {
                    let pixels = painted_as(*painted, size);
                    let accent = accent_of(&pixels);

                    (Seen::Whole(pixels.into()), Some(accent))
                }

                Source::File(path, fitting) => match vde_picture::read(path, longest) {
                    Ok(pixels) => {
                        let accent = accent_of(&pixels);
                        let placed = match fitting {
                            Fitting::Filled => vde_picture::covering(&pixels, size),
                            Fitting::Fitted => vde_picture::fitting(&pixels, size),
                            Fitting::Centred => vde_picture::centred(&pixels, size),
                            Fitting::Tiled => vde_picture::tiled(&pixels, size),
                        };

                        (Seen::Whole(placed.into()), Some(accent))
                    }

                    Err(error) => {
                        eprintln!("the wallpaper: {}: {error}", path.display());
                        (Seen::Broken, None)
                    }
                },
            };
            let mut wall = hung.wall.lock();

            if wall.size == size {
                wall.seen = seen;
                wall.accent = accent;
                drop(wall);
                (hung.tells)();
            }
        });
    }
}

fn accent_of(pixels: &Pixels) -> Rgb {
    const ENOUGH: usize = 6000;

    let (pixels, _) = pixels.bytes.as_chunks::<4>();
    let step = (pixels.len() / ENOUGH).max(1) | 1;

    most_seen_in(
        pixels
            .iter()
            .step_by(step)
            .map(|[blue, green, red, _]| Rgb::new(*red, *green, *blue)),
    )
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process, sync::mpsc::channel, time::Duration};

    use vde_core::{Pixels, Size};
    use vde_toolkit::{config::Fitting, widgets::Rect};

    use super::{Hung, Seen, Source};

    const PATIENCE: Duration = Duration::from_secs(10);
    const SCREEN: Rect = Rect::new(0.0, 0.0, 30.0, 20.0);

    #[test]
    fn a_picture_is_fitted_to_the_screen_and_to_the_next_one_too() {
        let path = env::temp_dir().join(format!("vde-scenery-{}.svg", process::id()));

        fs::write(
            &path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9">
            <rect width="9" height="9" fill="#0000ff"/></svg>"##,
        )
        .unwrap();

        let (sender, ready) = channel();
        let hung = Hung::from(Source::File(path.clone(), Fitting::Filled), move || {
            sender.send(()).is_ok()
        });

        for screen in [SCREEN, Rect::new(0.0, 0.0, 10.0, 40.0)] {
            hung.seen(screen);
            ready.recv_timeout(PATIENCE).unwrap();

            let Seen::Whole(picture) = hung.seen(screen) else {
                panic!("no picture");
            };

            assert_eq!(picture.size.width, screen.width as i32);
            assert_eq!(picture.size.height, screen.height as i32);
            assert_eq!(picture.bytes[..4], [255, 0, 0, 255]);
            assert!(hung.accent().is_some_and(|accent| accent.blue > accent.red));
        }

        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_picture_can_be_fitted_centred_or_tiled() {
        let path = env::temp_dir().join(format!("vde-scenery-modes-{}.png", process::id()));
        let pixels = Pixels {
            size: Size {
                width: 4,
                height: 2,
            },
            bytes: [0, 0, 255, 255].repeat(8),
        };

        vde_picture::write_an_opaque_png(&pixels, fs::File::create(&path).unwrap()).unwrap();

        let screen = Rect::new(0.0, 0.0, 8.0, 8.0);
        let load = |fitting| {
            let (sender, ready) = channel();
            let hung = Hung::from(Source::File(path.clone(), fitting), move || {
                sender.send(()).is_ok()
            });

            hung.seen(screen);
            ready.recv_timeout(PATIENCE).unwrap();

            let Seen::Whole(picture) = hung.seen(screen) else {
                panic!("no picture");
            };

            (picture, hung.accent())
        };

        fn at(picture: &vde_core::Picture, x: usize, y: usize) -> &[u8] {
            &picture.bytes[(y * picture.size.width as usize + x) * 4..][..4]
        }

        let (fitted, accent) = load(Fitting::Fitted);

        assert_eq!(at(&fitted, 0, 0), [0, 0, 0, 0]);
        assert_eq!(at(&fitted, 0, 2), [0, 0, 255, 255]);
        assert!(accent.is_some_and(|accent| accent.red > accent.blue));

        let (centred, _) = load(Fitting::Centred);

        assert_eq!(at(&centred, 0, 0), [0, 0, 0, 0]);
        assert_eq!(at(&centred, 2, 3), [0, 0, 255, 255]);
        assert_eq!(at(&centred, 6, 3), [0, 0, 0, 0]);

        let (tiled, _) = load(Fitting::Tiled);

        assert_eq!(at(&tiled, 0, 0), [0, 0, 255, 255]);
        assert_eq!(at(&tiled, 7, 7), [0, 0, 255, 255]);

        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_picture_that_is_not_there_is_broken() {
        let (sender, ready) = channel();
        let hung = Hung::from(
            Source::File(PathBuf::from("/no/such/picture.png"), Fitting::Filled),
            move || sender.send(()).is_ok(),
        );

        assert_eq!(hung.seen(SCREEN), Seen::NotYet);

        ready.recv_timeout(PATIENCE).unwrap();

        assert_eq!(hung.seen(SCREEN), Seen::Broken);
    }
}
