mod picture;

use std::path::{Path, PathBuf};

use vde_toolkit::widgets::{Rect, Sketch, mixed};

use crate::picture::{Hung, Seen};

#[derive(Clone, Default)]
pub struct Scenery {
    path: Option<PathBuf>,
    hung: Option<Hung>,
}

impl Scenery {
    pub fn show(
        &mut self,
        path: Option<&Path>,
        is_ready: impl Fn() -> bool + Send + Sync + 'static,
    ) {
        if path != self.path.as_deref() {
            self.path = path.map(Path::to_path_buf);
            self.hung = self.path.clone().map(|path| Hung::from(path, is_ready));
        }
    }

    pub fn draw(&self, screen: Rect, on: &mut Sketch<'_>) {
        match self.hung.as_ref().map(|hung| hung.seen(screen)) {
            Some(Seen::Whole(picture)) => on.picture(screen, &picture),
            Some(Seen::NotYet) => {}
            Some(Seen::Broken) | None => draw_the_hills(screen, on),
        }
    }
}

fn draw_the_hills(screen: Rect, on: &mut Sketch<'_>) {
    const HILLS: [(f32, f32, f32, f32); 4] = [
        (0.80, 0.46, 1.10, 0.06),
        (0.14, 0.62, 0.95, 0.11),
        (0.98, 0.72, 0.90, 0.17),
        (0.46, 0.84, 1.30, 0.24),
    ];

    let wear = *on.wear;

    for (middle, top, wide, share) in HILLS {
        let side = screen.width * wide;
        let hill = Rect::new(
            screen.x + screen.width * middle - side / 2.0,
            screen.y + screen.height * top,
            side,
            side,
        );

        on.fill(hill, mixed(wear.floor, wear.accent, share), side / 2.0);
    }
}
