use std::{any::Any, os::fd::OwnedFd, rc::Rc};

use vde_color::{Display, Matrix, Primaries, Transfer};
use vde_core::{DmaBuf, Rect, Rgba, Size};
use vde_vk::{Correction, Curve, Half, Painter, Pipelines, Stroke};

use crate::{
    error::{Error, Result},
    scene::{Image, Item, Quad, Scene},
};

pub struct Canvas {
    painter: Painter,
    correction: Correction,
    into_light: Matrix,
    borrowed: Vec<Rc<dyn Any>>,
}

impl Canvas {
    pub(crate) fn new(
        pipelines: &Rc<Pipelines>,
        size: Size,
        modifiers: &[u64],
        display: &Display,
    ) -> Result<Self> {
        let correction = display.correction().ok_or(Error::NoCorrection)?;
        let into_light = Primaries::BT709
            .conversion_to(&Primaries::WORKING)
            .ok_or(Error::NoCorrection)?;

        Ok(Self {
            painter: Painter::new(pipelines, size, modifiers)?,
            correction: Correction {
                rows: correction.0.map(|row| row.map(|value| value as f32)),
                curve: match display.transfer {
                    Transfer::Srgb => Curve::Srgb,
                    Transfer::Gamma(gamma) => Curve::Gamma(gamma as f32),
                    Transfer::Pq { white_nits } => Curve::Pq {
                        white_nits: white_nits as f32,
                    },
                },
            },
            into_light,
            borrowed: Vec::new(),
        })
    }

    pub fn exported(&self, half: Half) -> Result<DmaBuf> {
        Ok(self.painter.exported(half)?)
    }

    pub fn draw(&mut self, scene: &Scene, onto: Half) -> Result<Option<OwnedFd>> {
        let strokes: Vec<_> = scene
            .items()
            .iter()
            .filter_map(|item| match item {
                Item::Quad(quad) => Some(Stroke::Quad(self.lit(quad))),
                Item::Image(Image {
                    area,
                    seen,
                    picture,
                }) => Some(Stroke::Picture {
                    area: sides_of(area),
                    seen: *seen,
                    texture: &picture.texture,
                }),
                Item::Words(_) => None,
            })
            .collect();

        let done = self.painter.paint(&strokes, &self.correction, onto)?;

        self.borrowed = scene
            .items()
            .iter()
            .filter_map(|item| match item {
                Item::Image(image) => image.picture.lent.clone(),
                _ => None,
            })
            .collect();

        Ok(done)
    }

    pub fn pixels(&mut self) -> Result<Option<Vec<u8>>> {
        Ok(self.painter.pixels()?)
    }

    fn lit(&self, quad: &Quad) -> vde_vk::Quad {
        let Quad {
            area,
            colour,
            corner,
        } = quad;
        let [red, green, blue] = light_of(&self.into_light, *colour);

        vde_vk::Quad {
            area: sides_of(area),
            colour: [red, green, blue, f32::from(colour.alpha) / 255.0],
            corner: f32::from(*corner),
        }
    }
}

fn sides_of(area: &Rect) -> [f32; 4] {
    [
        area.origin.x,
        area.origin.y,
        area.size.width,
        area.size.height,
    ]
    .map(|side| side as f32)
}

fn light_of(into_light: &Matrix, colour: Rgba) -> [f32; 3] {
    let shown = [colour.red, colour.green, colour.blue]
        .map(|value| Transfer::Srgb.decoded(f64::from(value) / 255.0));

    into_light.applied_to(shown).map(|value| value as f32)
}

#[cfg(test)]
mod tests {
    use std::{any::Any, rc::Rc};

    use vde_color::{Chromaticity, Display, Primaries, Transfer};
    use vde_core::{DmaBuf, Rect, Rgba, Seen, Size};
    use vde_vk::Half;

    use crate::{Error, Image, Quad, Renderer, Scene};

    const SIZE: Size = Size {
        width: 16,
        height: 16,
    };
    const COLOURS: [Rgba; 6] = [
        Rgba::opaque(0x16, 0x18, 0x1d),
        Rgba::opaque(0x7a, 0xa2, 0xf7),
        Rgba::opaque(0xff, 0x00, 0x00),
        Rgba::opaque(0x00, 0xff, 0x00),
        Rgba::opaque(0x01, 0x02, 0x03),
        Rgba::opaque(0xff, 0xff, 0xff),
    ];

    fn shown(display: &Display, colour: Rgba) -> [u8; 3] {
        let renderer = Renderer::open(None).unwrap();
        let modifiers = renderer.modifiers(SIZE).unwrap();
        let mut canvas = renderer.canvas(SIZE, &modifiers, display).unwrap();
        let mut scene = Scene::default();

        scene.quad(Quad {
            area: Rect::new(0, 0, SIZE.width, SIZE.height),
            colour,
            corner: 0,
        });
        canvas.draw(&scene, Half::First).unwrap();

        let pixels = canvas.pixels().unwrap().unwrap();

        [pixels[2], pixels[1], pixels[0]]
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn a_colour_goes_to_an_srgb_display_and_comes_out_as_it_was() {
        for colour in COLOURS {
            assert_eq!(
                shown(&Display::SRGB, colour),
                [colour.red, colour.green, colour.blue]
            );
        }
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn a_picture_in_srgb_comes_out_as_it_was() {
        let renderer = Renderer::open(None).unwrap();
        let modifiers = renderer.modifiers(SIZE).unwrap();
        let mut canvas = renderer.canvas(SIZE, &modifiers, &Display::SRGB).unwrap();
        let picture = renderer.picture(SIZE, false).unwrap();
        let mut scene = Scene::default();

        let shown: Vec<u8> = (0..=u8::MAX)
            .flat_map(|value| [value, value.wrapping_mul(7), u8::MAX - value, u8::MAX])
            .collect();

        picture
            .fill(SIZE.width as u32 * 4, |bytes| {
                bytes.copy_from_slice(&shown);
                Ok(())
            })
            .unwrap();
        scene.image(Image {
            area: Rect::new(0, 0, SIZE.width, SIZE.height),
            seen: Seen::WHOLE,
            picture,
        });
        canvas.draw(&scene, Half::First).unwrap();

        for (found, wanted) in canvas.pixels().unwrap().unwrap().iter().zip(&shown) {
            assert!(found.abs_diff(*wanted) <= 1, "{found} is not {wanted}");
        }
    }

    fn drawn_by_a_program(renderer: &Renderer, modifier: u64) -> DmaBuf {
        let mut canvas = renderer.canvas(SIZE, &[modifier], &Display::SRGB).unwrap();
        let mut scene = Scene::default();

        for (at, colour) in (0..).zip(COLOURS) {
            scene.quad(Quad {
                area: Rect::new(at * 2, at, 2, SIZE.height),
                colour,
                corner: 0,
            });
        }

        canvas.draw(&scene, Half::First).unwrap();
        canvas.pixels().unwrap();
        canvas.exported(Half::First).unwrap()
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn a_picture_drawn_by_a_program_is_shown_from_where_it_is_in_every_layout() {
        let renderer = Renderer::open(None).unwrap();
        let modifiers = renderer.modifiers(SIZE).unwrap();
        let known = renderer.layouts();
        let mut canvas = renderer.canvas(SIZE, &modifiers, &Display::SRGB).unwrap();

        for modifier in modifiers {
            let drawn = drawn_by_a_program(&renderer, modifier);
            let is_known = known.iter().any(|layout| {
                (layout.format, layout.modifier, layout.planes as usize)
                    == (drawn.format, modifier, drawn.planes.len())
            });

            assert!(is_known, "{modifier:#x}");

            let picture = renderer.imported(&drawn).unwrap();
            let mut scene = Scene::default();

            for y in [0, 1] {
                scene.image(Image {
                    area: Rect::new(0, y, SIZE.width, SIZE.height),
                    seen: Seen::WHOLE,
                    picture: picture.clone(),
                });
            }

            for half in [Half::First, Half::Second] {
                canvas.draw(&scene, half).unwrap();
            }

            let pixels = canvas.pixels().unwrap().unwrap();

            for (at, colour) in COLOURS.into_iter().enumerate() {
                let found = (12 * 16 + at * 2) * 4;

                assert_eq!(
                    pixels[found..found + 3],
                    [colour.blue, colour.green, colour.red],
                    "{modifier:#x}"
                );
            }

            assert!(matches!(
                picture.fill(SIZE.width as u32 * 4, |_| Ok(())),
                Err(Error::Vulkan(vde_vk::Error::NotOurs))
            ));
        }
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn a_picture_that_does_not_fit_its_memory_or_is_not_known_is_refused() {
        let renderer = Renderer::open(None).unwrap();
        let drawn = drawn_by_a_program(&renderer, DmaBuf::LINEAR);
        let unknown = DmaBuf {
            format: 0,
            memory: drawn.memory.try_clone().unwrap(),
            planes: drawn.planes.clone(),
            ..drawn
        };
        let vast = DmaBuf {
            size: Size {
                width: 64,
                height: 4096,
            },
            ..drawn
        };

        assert!(matches!(
            renderer.imported(&unknown),
            Err(Error::Vulkan(vde_vk::Error::Format { format: 0 }))
        ));
        assert!(matches!(
            renderer.imported(&vast),
            Err(Error::Vulkan(vde_vk::Error::TooShort { .. }))
        ));
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn what_was_lent_is_given_back_once_another_frame_is_drawn_without_it() {
        let renderer = Renderer::open(None).unwrap();
        let modifiers = renderer.modifiers(SIZE).unwrap();
        let mut canvas = renderer.canvas(SIZE, &modifiers, &Display::SRGB).unwrap();
        let lender = Rc::new(());
        let mut scene = Scene::default();

        scene.image(Image {
            area: Rect::new(0, 0, 4, 4),
            seen: Seen::WHOLE,
            picture: renderer
                .picture(SIZE, true)
                .unwrap()
                .lent_by(Rc::clone(&lender) as Rc<dyn Any>),
        });
        canvas.draw(&scene, Half::First).unwrap();
        drop(scene);
        assert_eq!(Rc::strong_count(&lender), 2);

        canvas.draw(&Scene::default(), Half::Second).unwrap();
        assert_eq!(Rc::strong_count(&lender), 1);
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn the_shader_corrects_as_vde_color_does() {
        let panel = Primaries {
            red: Chromaticity { x: 0.664, y: 0.329 },
            green: Chromaticity { x: 0.279, y: 0.672 },
            blue: Chromaticity { x: 0.152, y: 0.044 },
            white: Chromaticity { x: 0.313, y: 0.329 },
        };
        let curves = [
            Transfer::Srgb,
            Transfer::Gamma(2.2),
            Transfer::Pq { white_nits: 203.0 },
        ];

        for transfer in curves {
            let display = Display {
                primaries: panel,
                transfer,
            };
            let conversion = Primaries::BT709.conversion_to(&panel).unwrap();

            for colour in COLOURS {
                let light = conversion.applied_to(
                    [colour.red, colour.green, colour.blue]
                        .map(|value| Transfer::Srgb.decoded(f64::from(value) / 255.0)),
                );
                let wanted = light.map(|light| (transfer.encoded(light) * 255.0).round() as u8);

                for (found, wanted) in shown(&display, colour).into_iter().zip(wanted) {
                    assert!(
                        found.abs_diff(wanted) <= 1,
                        "{transfer:?} {colour:?}: {found} is not {wanted}"
                    );
                }
            }
        }
    }
}
