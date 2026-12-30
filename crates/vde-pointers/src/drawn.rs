use vde_core::Pixels;
use vde_picture::decoded;

use crate::{
    error::{Error, Result},
    faces::Face,
};

const NOMINAL: u32 = 24;
const CANVAS: u32 = 32;
const STILL: &str = "rotate(0.0 ";

pub struct Step {
    pub size: u32,
    pub tip: (u32, u32),
    pub lasts: u32,
    pub pixels: Pixels,
}

impl Face {
    pub fn moves(&self) -> bool {
        self.whole.contains(STILL)
    }

    pub fn steps(&self) -> Result<Vec<Step>> {
        const SIZES: [u32; 10] = [24, 30, 32, 36, 42, 48, 60, 64, 72, 96];
        const SIZES_THAT_MOVE: [u32; 6] = [24, 30, 32, 36, 48, 72];
        const STEPS: u32 = 60;
        const LASTS: u32 = 17;

        if !self.moves() {
            return SIZES.iter().map(|size| self.step(*size, 0.0, 0)).collect();
        }

        SIZES_THAT_MOVE
            .iter()
            .flat_map(|size| (0..STEPS).map(move |at| (*size, f64::from(at * 360 / STEPS))))
            .map(|(size, turned)| self.step(size, turned, LASTS))
            .collect()
    }

    fn step(&self, size: u32, turned: f64, lasts: u32) -> Result<Step> {
        let across = (size * CANVAS).div_ceil(NOMINAL);
        let units = f64::from(across * NOMINAL) / f64::from(size);
        let drawing = self
            .fitted
            .filter(|_| size == NOMINAL)
            .unwrap_or(self.whole)
            .replacen(
                &format!(r#"viewBox="0 0 {CANVAS} {CANVAS}""#),
                &format!(r#"viewBox="0 0 {units} {units}""#),
                1,
            )
            .replace(STILL, &format!("rotate({turned} "));

        let pixels = decoded(drawing.as_bytes(), across).map_err(|source| Error::Drawing {
            name: self.name,
            source,
        })?;
        let on_a_pixel = |point: f64| (point * f64::from(size) / f64::from(NOMINAL)).floor() as u32;

        Ok(Step {
            size,
            tip: (on_a_pixel(self.tip.0), on_a_pixel(self.tip.1)),
            lasts,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::faces::FACES;

    #[test]
    fn nothing_is_cut_off_at_the_edge_of_any_size_or_step() {
        for face in &FACES {
            for step in face.steps().unwrap() {
                let (wide, tall) = (
                    step.pixels.size.width as usize,
                    step.pixels.size.height as usize,
                );
                let is_seen = |x: usize, y: usize| step.pixels.bytes[(y * wide + x) * 4 + 3] > 0;

                let is_cut = (0..wide).any(|x| is_seen(x, 0) || is_seen(x, tall - 1))
                    || (0..tall).any(|y| is_seen(0, y) || is_seen(wide - 1, y));

                assert_eq!(wide as u32, (step.size * 32).div_ceil(24), "{}", face.name);
                assert_eq!(wide, tall, "{}", face.name);
                assert!(!is_cut, "{} at {}", face.name, step.size);
            }
        }
    }

    #[test]
    fn what_waits_turns_and_the_rest_stands_still() {
        let moving: Vec<&str> = FACES
            .iter()
            .filter(|face| face.moves())
            .map(|face| face.name)
            .collect();
        let wait = FACES.iter().find(|face| face.name == "wait").unwrap();
        let steps = wait.steps().unwrap();

        assert_eq!(moving, ["progress", "wait"]);
        assert_eq!(steps.len(), 6 * 60);
        assert_ne!(steps[0].pixels.bytes, steps[15].pixels.bytes);
    }
}
