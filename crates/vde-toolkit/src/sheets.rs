use std::os::fd::OwnedFd;

use vde_color::Display;
use vde_core::{DmaBuf, Rect, Size};
use vde_render::{Canvas, Depth, Half, Onto, Renderer, Scene};
use vde_wayland::{Buffer, LINEAR_LIGHT, Window};

use crate::error::{Error, Result};

struct Sheet {
    half: Half,
    is_free: bool,
    buffer: Buffer,
}

pub struct Sheets {
    pub size: Size,
    pub asked: Depth,
    sheets: [Sheet; 2],
    canvas: Canvas,
}

impl Sheets {
    pub fn format_for(wire: &Window) -> Result<u32> {
        [DmaBuf::ARGB8888, DmaBuf::XRGB8888]
            .into_iter()
            .find(|format| !wire.layouts(*format).is_empty())
            .ok_or(Error::NoPictures)
    }

    pub fn new(
        renderer: &Renderer,
        wire: &mut Window,
        size: Size,
        format: u32,
        asked: Depth,
    ) -> Result<Self> {
        let in_half_floats = (asked == Depth::Half)
            .then(|| in_half_floats(format))
            .flatten()
            .and_then(|format| Self::made(renderer, wire, size, format, Depth::Half).ok());
        let made = match in_half_floats {
            Some(made) => made,
            None => Self::made(renderer, wire, size, format, Depth::Eight)?,
        };

        Ok(Self { asked, ..made })
    }

    fn made(
        renderer: &Renderer,
        wire: &mut Window,
        size: Size,
        format: u32,
        depth: Depth,
    ) -> Result<Self> {
        let taken = wire.layouts(format);
        let mut common = renderer.modifiers_in(size, depth)?;

        common.retain(|modifier| taken.contains(modifier));

        if common.is_empty() {
            return Err(Error::NoCommonLayout);
        }

        let onto = Onto {
            depth,
            ..Onto::plain(size)
        };
        let canvas = renderer.canvas_onto(onto, &common, &display_of(depth))?;
        let mut sheet = |half| {
            let drawn = DmaBuf {
                format,
                ..canvas.exported(half)?
            };
            let buffer = wire.buffer(&drawn).ok_or(Error::NoPictures)?;

            Ok::<_, Error>(Sheet {
                half,
                is_free: true,
                buffer: match depth {
                    Depth::Half => buffer.in_linear_light(),
                    Depth::Eight | Depth::Ten => buffer,
                },
            })
        };

        Ok(Self {
            size,
            asked: depth,
            sheets: [sheet(Half::First)?, sheet(Half::Second)?],
            canvas,
        })
    }

    pub fn has_a_free_one(&self) -> bool {
        self.sheets.iter().any(|sheet| sheet.is_free)
    }

    pub fn are_all_free(&self) -> bool {
        self.sheets.iter().all(|sheet| sheet.is_free)
    }

    pub fn draw(&mut self, scene: &Scene) -> Result<Option<(usize, Option<OwnedFd>)>> {
        let Some(at) = self.sheets.iter().position(|sheet| sheet.is_free) else {
            return Ok(None);
        };
        let done = self.canvas.draw(scene, self.sheets[at].half)?;

        self.sheets[at].is_free = false;
        Ok(Some((at, done)))
    }

    pub fn changed(&self) -> &[Rect] {
        self.canvas.changed()
    }

    pub fn buffer(&self, at: usize) -> &Buffer {
        &self.sheets[at].buffer
    }

    pub fn was_freed(&mut self, number: u64) {
        for sheet in &mut self.sheets {
            sheet.is_free |= sheet.buffer.number == number;
        }
    }
}

pub fn display_of(depth: Depth) -> Display {
    match depth {
        Depth::Half => Display::linear(LINEAR_LIGHT),
        Depth::Eight | Depth::Ten => Display::SRGB,
    }
}

const fn in_half_floats(format: u32) -> Option<u32> {
    match format {
        DmaBuf::ARGB8888 => Some(DmaBuf::ABGR16161616F),
        DmaBuf::XRGB8888 => Some(DmaBuf::XBGR16161616F),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{DmaBuf, in_half_floats};

    #[test]
    fn half_floats_are_see_through_or_not_as_the_window_was() {
        assert_eq!(
            in_half_floats(DmaBuf::ARGB8888),
            Some(DmaBuf::ABGR16161616F)
        );
        assert_eq!(
            in_half_floats(DmaBuf::XRGB8888),
            Some(DmaBuf::XBGR16161616F)
        );
        assert_eq!(in_half_floats(DmaBuf::ABGR16161616F), None);
    }

    mod drawn {
        use vde_color::{Colours, Primaries, Signal, Transfer};
        use vde_core::{Bytes, Picture, Pixels, Rgb, Size};
        use vde_render::{Depth, Framed, Onto, Renderer, Scene, Sketched};
        use vde_widgets::{Rect, Shape, Size as Written, Tint};

        use super::super::display_of;

        const WINDOW: Size = Size {
            width: 128,
            height: 96,
        };
        const SIDE: i32 = 16;
        const WIDE_AT: (i32, i32) = (24, 24);
        const P3_RED: [u8; 4] = [0, 0, 255, 255];
        const P3_ORANGE: [u8; 4] = [50, 100, 200, 255];
        const ORANGE_CLIPPED: [u8; 4] = [36, 93, 214, 255];

        fn picture_of(halves: [[u8; 4]; 2], colours: Option<Colours>) -> Picture {
            let bytes: Vec<u8> = (0..SIDE * SIDE)
                .flat_map(|at| halves[usize::from(at % SIDE >= SIDE / 2)])
                .collect();
            let size = Size {
                width: SIDE,
                height: SIDE,
            };

            let pixels = Pixels {
                size,
                bytes: Bytes::from(bytes),
            };

            Picture::written_in(pixels, colours)
        }

        fn scene() -> Scene {
            let side = SIDE as f32;
            let in_display_p3 = Colours {
                primaries: Primaries::DISPLAY_P3,
                signal: Signal::Srgb,
            };
            let fill = |rect, colour, radius| Shape::Fill {
                rect,
                tint: Tint::solid(colour),
                radius,
            };
            let shown = |x: f32, y: f32, picture| Shape::Picture {
                rect: Rect::new(x, y, side, side),
                picture,
                opacity: 1.0,
            };

            let mut scene = Scene::default();

            scene.framed = Some(Framed {
                window: Rect::new(8.0, 8.0, 112.0, 80.0),
                corner: 10.0,
                shadow: 8.0,
            });
            scene.sketched(Sketched {
                shapes: vec![
                    fill(
                        Rect::new(8.0, 8.0, 112.0, 80.0),
                        Rgb::new(0x16, 0x18, 0x1d),
                        0.0,
                    ),
                    fill(
                        Rect::new(56.0, 16.0, 56.0, 24.0),
                        Rgb::new(0x7a, 0xa2, 0xf7),
                        8.0,
                    ),
                    Shape::Text {
                        x: 56.0,
                        y: 48.0,
                        text: "Photographs".to_owned(),
                        size: Written::Large,
                        tint: Tint::solid(Rgb::new(0xff, 0xff, 0xff)),
                        behind: Rgb::new(0x16, 0x18, 0x1d),
                        is_bold: false,
                    },
                    shown(
                        24.0,
                        56.0,
                        picture_of([[0, 255, 0, 255], [30, 60, 90, 255]], None),
                    ),
                    shown(
                        WIDE_AT.0 as f32,
                        WIDE_AT.1 as f32,
                        picture_of([P3_RED, P3_ORANGE], Some(in_display_p3)),
                    ),
                ],
                from: (0.0, 0.0),
                scale: 1.0,
                stretched: (1.0, 1.0),
            });
            scene
        }

        fn read_back(renderer: &Renderer, depth: Depth) -> Vec<u8> {
            let onto = Onto {
                depth,
                ..Onto::plain(WINDOW)
            };
            let mut canvas = renderer.canvas_to_read(onto, &display_of(depth)).unwrap();

            canvas.draw_to_read(&scene()).unwrap();
            canvas.read().unwrap().unwrap().to_vec()
        }

        fn from_half(bits: u16) -> f64 {
            let sign = if bits >> 15 == 0 { 1.0 } else { -1.0 };
            let exponent = i32::from(bits >> 10 & 0x1f);
            let fraction = f64::from(bits & 0x3ff) / 1024.0;

            match exponent {
                0 => sign * fraction * 2.0_f64.powi(-14),
                _ => sign * (1.0 + fraction) * 2.0_f64.powi(exponent - 15),
            }
        }

        fn light_at(half: &[u8], x: i32, y: i32) -> [f64; 4] {
            let at = ((y * WINDOW.width + x) * 8) as usize;

            [0, 2, 4, 6]
                .map(|part| from_half(u16::from_le_bytes([half[at + part], half[at + part + 1]])))
        }

        fn eight_at(eight: &[u8], x: i32, y: i32) -> [u8; 4] {
            let at = ((y * WINDOW.width + x) * 4) as usize;

            eight[at..at + 4].try_into().unwrap()
        }

        fn is_hardly_other(found: f64, wanted: f64) -> bool {
            const LEFT_BY_HALF_FLOATS: f64 = 2e-4;

            let light = |level: f64| Transfer::REFERENCE.decoded(level / 255.0);

            (found - wanted).abs() <= 1.0
                || (light(found) - light(wanted)).abs() <= LEFT_BY_HALF_FLOATS
        }

        fn as_srgb_shows([red, green, blue, alpha]: [f64; 4]) -> [f64; 4] {
            if alpha <= 0.0 {
                return [0.0; 4];
            }

            let into_srgb = Primaries::BT2020.conversion_to(&Primaries::BT709).unwrap();
            let [red, green, blue] = into_srgb
                .applied_to([red / alpha, green / alpha, blue / alpha])
                .map(|light| Transfer::REFERENCE.encoded(light.clamp(0.0, 1.0)) * alpha * 255.0);

            [blue, green, red, alpha * 255.0]
        }

        #[test]
        #[ignore = "needs a Vulkan driver"]
        fn in_half_floats_a_wide_colour_is_itself_and_the_rest_of_the_window_as_in_eight_bits() {
            let renderer = Renderer::open_to_draw().unwrap();

            let half = read_back(&renderer, Depth::Half);
            let eight = read_back(&renderer, Depth::Eight);

            let (left, top) = WIDE_AT;
            let into_p3 = Primaries::BT2020
                .conversion_to(&Primaries::DISPLAY_P3)
                .unwrap();

            let [red, green, blue, alpha] = light_at(&half, left + 4, top + 8);

            let in_p3 = into_p3.applied_to([red, green, blue]);

            assert!((alpha - 1.0).abs() < 0.005);
            assert!(
                (in_p3[0] - 1.0).abs() < 0.005 && in_p3[1].abs() < 0.005 && in_p3[2].abs() < 0.005,
                "{in_p3:?}"
            );
            assert_eq!(eight_at(&eight, left + 4, top + 8), P3_RED);
            assert!(
                eight_at(&eight, left + 12, top + 8)
                    .into_iter()
                    .zip(ORANGE_CLIPPED)
                    .all(|(drawn, clipped)| drawn.abs_diff(clipped) <= 1),
                "{:?}",
                eight_at(&eight, left + 12, top + 8)
            );

            let mut see_through = 0;

            for y in 0..WINDOW.height {
                for x in 0..WINDOW.width {
                    let is_wide =
                        (left..left + SIDE).contains(&x) && (top..top + SIDE).contains(&y);

                    if is_wide {
                        continue;
                    }

                    let wanted = eight_at(&eight, x, y);
                    let found = as_srgb_shows(light_at(&half, x, y));

                    see_through += u32::from(wanted[3] > 0 && wanted[3] < 255);

                    assert!(
                        found
                            .into_iter()
                            .zip(wanted)
                            .all(|(found, wanted)| is_hardly_other(found, f64::from(wanted))),
                        "at {x} {y}: {found:?} for {wanted:?}"
                    );
                }
            }

            assert!(see_through > 100, "{see_through}");
        }
    }
}
