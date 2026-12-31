use std::{
    env, fs,
    fs::File,
    path::{Path, PathBuf},
    process,
};

use gif::{Encoder, Repeat};
use vde_core::{Pixels, Size};

pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        let folder = env::temp_dir().join(format!("vde-view-{name}-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    pub fn at(&self, name: &str) -> PathBuf {
        if name.is_empty() {
            self.0.clone()
        } else {
            self.0.join(name)
        }
    }

    pub fn picture(&self, name: &str, (width, height): (i32, i32)) -> PathBuf {
        let path = self.at(name);

        written(&path, (width, height));
        path
    }

    pub fn moving(&self, name: &str, frames: u8) -> PathBuf {
        const HUNDREDTHS: u16 = 3;

        let path = self.at(name);
        let mut encoder = Encoder::new(File::create(&path).unwrap(), 2, 2, &[]).unwrap();

        encoder.set_repeat(Repeat::Infinite).unwrap();

        for number in 1..=frames {
            let mut frame =
                gif::Frame::from_grayscale_with_alpha(2, 2, &[number * 40, 255].repeat(4));

            frame.delay = HUNDREDTHS;
            encoder.write_frame(&frame).unwrap();
        }

        drop(encoder);
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn written(path: &Path, (width, height): (i32, i32)) {
    let pixels = Pixels {
        size: Size { width, height },
        bytes: (0..width * height)
            .flat_map(|at| [at as u8, (at / width) as u8, 80, 255])
            .collect(),
    };

    vde_picture::write_a_png(&pixels, File::create(path).unwrap()).unwrap();
}
