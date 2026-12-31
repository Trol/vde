use std::{ops::Deref, path::PathBuf, sync::Arc, thread};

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

                Source::File(path, fitting) => match vde_picture::read_outside(path, longest) {
                    Ok(pixels) => {
                        let accent = accent_of(&pixels);
                        let placed = match fitting {
                            Fitting::Filled => vde_core::covering(&pixels, size),
                            Fitting::Fitted => vde_core::fitting(&pixels, size),
                            Fitting::Centred => vde_core::centred(&pixels, size),
                            Fitting::Tiled => vde_core::tiled(&pixels, size),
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

fn accent_of<Held: Deref<Target = [u8]>>(pixels: &Pixels<Held>) -> Rgb {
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
    use std::{
        env, fs,
        os::{fd::AsFd, unix::net::UnixStream},
        path::PathBuf,
        process::{self, Command},
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc::channel,
        },
        time::Duration,
    };

    use vde_core::{Pixels, Size};
    use vde_toolkit::{config::Fitting, render::Pages, widgets::Rect};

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
    fn a_picture_decoded_apart_is_hung_the_same_and_one_that_crashes_leaves_it_broken() {
        let path = env::temp_dir().join(format!("vde-scenery-apart-{}.png", process::id()));
        let pixels = Pixels {
            size: Size {
                width: 40,
                height: 20,
            },
            bytes: [200, 30, 10, 255].repeat(40 * 20),
        };

        vde_picture::write_an_opaque_png(&pixels, fs::File::create(&path).unwrap()).unwrap();

        let hang = || {
            let (sender, ready) = channel();
            let hung = Hung::from(Source::File(path.clone(), Fitting::Filled), move || {
                sender.send(()).is_ok()
            });

            hung.seen(SCREEN);
            ready.recv_timeout(PATIENCE).unwrap();
            (hung.seen(SCREEN), hung.accent())
        };
        let bytes = |seen: &Seen| match seen {
            Seen::Whole(picture) => picture.bytes.to_vec(),
            other => panic!("{other:?}"),
        };
        let (here, accent) = hang();
        let started = AtomicUsize::new(0);

        vde_picture::makes_pictures_by(
            move || {
                if started.fetch_add(1, Ordering::Relaxed) == 0 {
                    let mut program = Command::new("/bin/sh");

                    program.args(["-c", "exit 1"]);
                    program
                } else {
                    let mut program = Command::new("/proc/self/exe");

                    program.args([
                        "--ignored",
                        "--exact",
                        "picture::tests::the_picture_is_decoded_here_for_the_test_above",
                    ]);
                    program
                }
            },
            &Pages,
            PATIENCE,
        );

        assert_eq!(hang(), (Seen::Broken, None));

        let (apart, accent_apart) = hang();

        assert_eq!(bytes(&apart), bytes(&here));
        assert_eq!(accent_apart, accent);
        assert!(accent.is_some_and(|accent| accent.blue > accent.red));

        fs::remove_file(&path).unwrap();
    }

    #[test]
    #[ignore = "only the test above starts it"]
    fn the_picture_is_decoded_here_for_the_test_above() {
        let talk = std::io::stdin().as_fd().try_clone_to_owned().unwrap();

        if UnixStream::from(talk).local_addr().is_ok() {
            vde_picture::made_until_left_by(&Pages).unwrap();
        }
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
