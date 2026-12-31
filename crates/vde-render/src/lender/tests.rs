mod drawn {
    use std::rc::Rc;

    use vde_color::{Coefficients, Range, Yuv};
    use vde_core::{DmaBuf, Size};
    use vde_vk::{Depth, Device, Error, Instance, Parted, Parting, Sheet};

    type Rgb = [u32; 3];

    #[derive(Clone, Copy, Debug)]
    struct Film {
        format: u32,
        depth: Depth,
        bits: u32,
        coefficients: Coefficients,
    }

    const FILMS: [Film; 2] = [
        Film {
            format: DmaBuf::NV12,
            depth: Depth::Eight,
            bits: 8,
            coefficients: Coefficients::Bt709,
        },
        Film {
            format: DmaBuf::P010,
            depth: Depth::Ten,
            bits: 10,
            coefficients: Coefficients::Bt2020,
        },
    ];

    impl Film {
        const fn most(self) -> u32 {
            (1 << self.bits) - 1
        }

        fn packed(self, [red, green, blue]: Rgb) -> [u8; 4] {
            (red << (2 * self.bits) | green << self.bits | blue).to_le_bytes()
        }

        fn codes(self, rgb: [f64; 3]) -> [f64; 3] {
            let yuv = Yuv {
                coefficients: self.coefficients,
                ..Yuv::default()
            };
            let whole = if self.bits > 8 { 65535.0 / 64.0 } else { 255.0 };

            yuv.from_rgb(Range::Limited, self.bits)
                .applied_to(rgb)
                .map(|sample| sample * whole)
        }

        fn read(self, plane: &[u8]) -> Vec<f64> {
            if self.bits == 8 {
                return plane.iter().copied().map(f64::from).collect();
            }

            plane
                .as_chunks()
                .0
                .iter()
                .map(|sample| {
                    let sample = u16::from_le_bytes(*sample);

                    assert_eq!(sample % 64, 0, "bits below the ten are not empty");
                    f64::from(sample / 64)
                })
                .collect()
        }
    }

    fn device() -> Device {
        let instance = Instance::open().unwrap();
        let adapters = instance.adapters().unwrap();
        let able = adapters.iter().find(|adapter| adapter.can_draw()).unwrap();

        instance.device_to_draw(able).unwrap()
    }

    fn sheet_of(
        device: &Device,
        film: Film,
        size: Size,
        at: &impl Fn(i32, i32) -> Rgb,
    ) -> Rc<Sheet> {
        let bytes: Vec<u8> = (0..size.height)
            .flat_map(|y| (0..size.width).flat_map(move |x| film.packed(at(x, y))))
            .collect();

        Sheet::in_memory(device, size, film.depth, &bytes).unwrap()
    }

    fn parted(film: Film, size: Size, at: &impl Fn(i32, i32) -> Rgb) -> [Vec<f64>; 2] {
        let device = device();
        let sheet = sheet_of(&device, film, size, at);
        let onto = Parted::in_memory(&device, size.even(), film.format).unwrap();
        let mut parting = Parting::new(&device, size, film.format).unwrap();

        let _ = parting.parts(&sheet, &onto).unwrap();

        parting.wait().unwrap();
        onto.read(&device).unwrap().map(|plane| film.read(&plane))
    }

    fn assert_is_as_vde_color_says(film: Film, size: Size, at: &impl Fn(i32, i32) -> Rgb) {
        const A_STEP: f64 = 1.0;

        let [light, colour] = parted(film, size, at);
        let Size { width, height } = size.even();

        let seen = |x: i32, y: i32| {
            at(x.clamp(0, width - 1), y.clamp(0, height - 1))
                .map(|channel| f64::from(channel) / f64::from(film.most()))
        };
        let near = |found: f64, wanted: f64, what: &str, x, y| {
            assert!(
                (found - wanted).abs() <= A_STEP,
                "{film:?} {size:?} {what} at {x} {y}: {found} is not {wanted}"
            );
        };

        assert_eq!(light.len(), (width * height) as usize);
        assert_eq!(colour.len(), (width * height / 2) as usize);

        for y in 0..height {
            for x in 0..width {
                let [wanted, _, _] = film.codes(seen(x, y));

                near(light[(y * width + x) as usize], wanted, "light", x, y);
            }
        }

        for y in 0..height / 2 {
            for x in 0..width / 2 {
                let around = [(-1, 0.125), (0, 0.25), (1, 0.125)]
                    .into_iter()
                    .flat_map(|(across, share)| [(across, 0, share), (across, 1, share)])
                    .fold([0.0; 3], |sum: [f64; 3], (across, down, share)| {
                        let colour = seen(2 * x + across, 2 * y + down);

                        [0, 1, 2].map(|channel| colour[channel].mul_add(share, sum[channel]))
                    });
                let [_, blue, red] = film.codes(around);
                let at = (y * width + 2 * x) as usize;

                near(colour[at], blue, "blue", x, y);
                near(colour[at + 1], red, "red", x, y);
            }
        }
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn known_patches_are_parted_into_the_codes_the_standards_print() {
        const SIZE: Size = Size {
            width: 32,
            height: 4,
        };
        const BARS: [Rgb; 8] = [
            [1, 1, 1],
            [1, 1, 0],
            [0, 1, 1],
            [0, 1, 0],
            [1, 0, 1],
            [1, 0, 0],
            [0, 0, 1],
            [0, 0, 0],
        ];
        const BT709: [[u32; 3]; 8] = [
            [235, 128, 128],
            [219, 16, 138],
            [188, 154, 16],
            [173, 42, 26],
            [78, 214, 230],
            [63, 102, 240],
            [32, 240, 118],
            [16, 128, 128],
        ];
        const BT2020: [[u32; 3]; 8] = [
            [940, 512, 512],
            [888, 64, 548],
            [710, 637, 64],
            [658, 189, 100],
            [346, 835, 924],
            [294, 387, 960],
            [116, 960, 476],
            [64, 512, 512],
        ];

        for (film, printed) in FILMS.into_iter().zip([BT709, BT2020]) {
            let bar = |x: i32, _| BARS[(x / 4) as usize].map(|channel| channel * film.most());
            let [light, colour] = parted(film, SIZE, &bar);

            for (at, [luma, blue, red]) in printed.into_iter().enumerate() {
                let middle = 4 * at + 2;
                let found = [light[middle], colour[middle], colour[middle + 1]];

                for (found, wanted) in found.into_iter().zip([luma, blue, red]) {
                    assert!(
                        (found - f64::from(wanted)).abs() <= 1.0,
                        "{film:?} bar {at}: {found} is not {wanted}"
                    );
                }
            }
        }
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn every_point_is_parted_as_vde_color_says_to_the_edges_of_odd_and_even_pictures() {
        for film in FILMS {
            let at = |x: i32, y: i32| {
                [(37, 91, 5), (113, 29, 71), (59, 7, 143)].map(|(across, down, from)| {
                    (x * across + y * down + from).unsigned_abs() * 13 % (film.most() + 1)
                })
            };

            for (width, height) in [
                (16, 8),
                (17, 8),
                (16, 9),
                (33, 21),
                (2, 2),
                (3, 3),
                (50, 34),
            ] {
                assert_is_as_vde_color_says(film, Size { width, height }, &at);
            }
        }
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn the_second_picture_onto_the_same_planes_leaves_nothing_of_the_first() {
        const SIZE: Size = Size {
            width: 16,
            height: 8,
        };

        let device = device();

        for film in FILMS {
            let onto = Parted::in_memory(&device, SIZE, film.format).unwrap();
            let mut parting = Parting::new(&device, SIZE, film.format).unwrap();

            for (level, luma) in [(film.most(), 235), (0, 16)] {
                let sheet = sheet_of(&device, film, SIZE, &|_, _| [level; 3]);
                let _ = parting.parts(&sheet, &onto).unwrap();

                parting.wait().unwrap();

                let [light, colour] = onto.read(&device).unwrap().map(|plane| film.read(&plane));
                let steps = f64::from(1_u32 << (film.bits - 8));

                assert!(light.iter().all(|found| *found == f64::from(luma) * steps));
                assert!(colour.iter().all(|found| *found == 128.0 * steps));
            }
        }
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn what_is_parted_is_held_until_the_gpu_is_done_with_it() {
        const SIZE: Size = Size {
            width: 16,
            height: 8,
        };

        let device = device();

        let mut parting = Parting::new(&device, SIZE, DmaBuf::NV12).unwrap();
        let sheet = sheet_of(&device, FILMS[0], SIZE, &|_, _| [0; 3]);
        let onto = Parted::in_memory(&device, SIZE, DmaBuf::NV12).unwrap();

        let _ = parting.parts(&sheet, &onto).unwrap();

        assert_eq!((Rc::strong_count(&sheet), Rc::strong_count(&onto)), (2, 2));

        parting.wait().unwrap();

        assert_eq!((Rc::strong_count(&sheet), Rc::strong_count(&onto)), (1, 1));
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn planes_of_another_size_or_format_are_refused() {
        let device = device();
        let size = |width, height| Size { width, height };

        let mut parting = Parting::new(&device, size(17, 9), DmaBuf::NV12).unwrap();
        let sheet = sheet_of(&device, FILMS[0], size(17, 9), &|_, _| [0; 3]);
        let onto = |size, format| Parted::in_memory(&device, size, format).unwrap();

        assert!(matches!(
            parting.parts(&sheet, &onto(size(18, 8), DmaBuf::NV12)),
            Err(Error::OtherSize)
        ));
        assert!(matches!(
            parting.parts(&sheet, &onto(size(16, 8), DmaBuf::P010)),
            Err(Error::OtherFormat)
        ));
        assert!(
            parting
                .parts(&sheet, &onto(size(16, 8), DmaBuf::NV12))
                .is_ok()
        );
        assert!(matches!(
            Parting::new(&device, size(1, 9), DmaBuf::NV12),
            Err(Error::NoSuchSize { width: 0, .. })
        ));
        assert!(matches!(
            Parting::new(&device, size(16, 8), DmaBuf::XRGB8888),
            Err(Error::Format { .. })
        ));
    }
}
