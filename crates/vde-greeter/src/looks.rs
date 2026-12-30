use std::{collections::HashMap, path::Path, thread};

use vde_core::{Picture, Pixels, Size};
use vde_greet::Welcome;
use vde_programs::{Dress, Icons, Shelf};

#[derive(Clone, Debug, Default)]
pub struct Looks {
    faces: HashMap<String, Picture>,
    desktops: HashMap<String, Picture>,
}

impl Looks {
    pub fn found(welcome: Welcome, dress: Dress, told: impl FnOnce(Self) + Send + 'static) {
        thread::spawn(move || {
            let mut shelf = Shelf::default();
            let icons = shelf.icons(&dress);
            let faces = welcome
                .people
                .iter()
                .filter_map(|guest| Some((guest.name.clone(), face(guest.picture.as_deref()?)?)))
                .collect();
            let desktops = welcome
                .desktops
                .iter()
                .filter_map(|desktop| Some((desktop.id.clone(), icon_of(&desktop.id, icons)?)))
                .collect();

            told(Self { faces, desktops });
        });
    }

    pub fn face_of(&self, person: &str) -> Option<&Picture> {
        self.faces.get(person)
    }

    pub fn icon_of(&self, desktop: &str) -> Option<&Picture> {
        self.desktops.get(desktop)
    }
}

fn icon_of(desktop: &str, icons: &mut Icons) -> Option<Picture> {
    const SIDE: u32 = 48;
    const CALLED: [(&str, &str); 4] = [
        ("plasma", "kde"),
        ("gnome", "gnome-logo-icon"),
        ("cinnamon", "cinnamon"),
        ("xfce", "xfce4-logo"),
    ];

    let name = desktop.rsplit('/').next().unwrap_or(desktop).to_lowercase();
    let called = CALLED
        .iter()
        .find(|(begins, _)| name.starts_with(begins))
        .map_or(name.as_str(), |(_, icon)| *icon);

    icons.drawn(called, SIDE)
}

fn face(path: &Path) -> Option<Picture> {
    const SIDE: i32 = 256;

    let square = Size {
        width: SIDE,
        height: SIDE,
    };
    let read = vde_picture::read(path, SIDE.unsigned_abs())
        .inspect_err(|error| eprintln!("vde-greeter: a picture of a person is not shown: {error}"))
        .ok()?;

    Some(in_a_circle(vde_picture::covering(&read, square)).into())
}

fn in_a_circle(mut pixels: Pixels) -> Pixels {
    let (width, height) = (
        pixels.size.width.max(1) as f32,
        pixels.size.height.max(1) as f32,
    );
    let radius = width.min(height) / 2.0;
    let across = pixels.size.width.max(1) as usize;

    for (place, pixel) in pixels
        .bytes
        .as_chunks_mut::<{ Pixels::BYTES_OF_ONE }>()
        .0
        .iter_mut()
        .enumerate()
    {
        let x = (place % across) as f32 + 0.5 - width / 2.0;
        let y = (place / across) as f32 + 0.5 - height / 2.0;
        let inside = (radius - x.hypot(y) + 0.5).clamp(0.0, 1.0);

        for part in pixel {
            *part = (f32::from(*part) * inside).round() as u8;
        }
    }

    pixels
}

#[cfg(test)]
mod tests {
    use vde_core::{Pixels, Size};

    use super::in_a_circle;

    #[test]
    fn a_face_is_whole_in_the_middle_and_gone_at_the_corners() {
        const SIDE: usize = 32;

        let mut square = Pixels::clear(Size {
            width: SIDE as i32,
            height: SIDE as i32,
        });

        square.bytes.fill(200);

        let round = in_a_circle(square);
        let at = |x: usize, y: usize| round.bytes[(y * SIDE + x) * Pixels::BYTES_OF_ONE];

        assert_eq!(at(16, 16), 200);
        assert_eq!(at(16, 1), 200);
        assert_eq!(at(0, 0), 0);
        assert_eq!(at(31, 31), 0);
    }
}
