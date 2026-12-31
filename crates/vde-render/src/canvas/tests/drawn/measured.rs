use std::{thread, time::Duration};

use vde_color::{
    Alpha, Chroma, Coefficients, Described, Display, FollowedLight, LIGHT_STEPS, LightCounts, Nits,
    Primaries, Range, RollOff, Signal, Stored, Transfer, Yuv,
};
use vde_core::{DmaBuf, Rect, Seen, Size};
use vde_vk::{Depth, Onto};

use super::{pack_half, pack_ten, unpack_eight};
use crate::{Error, Image, Measuring, Picture, Renderer, Scene};

const WHITE: f64 = 203.0;
const BOARD: Size = Size {
    width: 160,
    height: 90,
};
const PQ: Described = Described {
    primaries: Primaries::BT2020,
    signal: Signal::Pq,
    nits: Signal::Pq.usual_nits(),
    brightest: None,
    target: None,
};

const SCRGB: Described = Described {
    primaries: Primaries::BT709,
    signal: Signal::Linear,
    nits: Nits {
        white: WHITE,
        ..Signal::Linear.usual_nits()
    },
    brightest: None,
    target: None,
};

fn signal_of(nits: f64) -> f64 {
    Transfer::Pq { white_nits: WHITE }.encoded(nits / WHITE)
}

fn filled(
    renderer: &Renderer,
    size: Size,
    depth: Depth,
    pixel: impl Fn(i32, i32) -> Vec<u8>,
) -> Picture {
    let picture = renderer.picture_in(size, depth, true).unwrap();
    let bytes: Vec<u8> = (0..size.height)
        .flat_map(|y| (0..size.width).map(move |x| (x, y)))
        .flat_map(|(x, y)| pixel(x, y))
        .collect();

    picture
        .fill(
            size.width as u32 * depth.bytes_of_a_pixel() as u32,
            |into| {
                into.copy_from_slice(&bytes);
                Ok(())
            },
        )
        .unwrap();
    picture
}

fn in_ten_bits(renderer: &Renderer, nits: impl Fn(i32, i32) -> f64) -> Picture {
    filled(renderer, BOARD, Depth::Ten, |x, y| {
        pack_ten([signal_of(nits(x, y)); 3]).to_vec()
    })
}

fn in_half_floats(renderer: &Renderer, nits: impl Fn(i32, i32) -> f64) -> Picture {
    filled(renderer, BOARD, Depth::Half, |x, y| {
        pack_half([signal_of(nits(x, y)); 3]).to_vec()
    })
}

fn in_yuv(renderer: &Renderer, format: u32, nits: impl Fn(i32, i32) -> f64) -> Picture {
    let write = |code: f64| match format {
        DmaBuf::NV12 => vec![code.round() as u8],
        _ => (((code * 4.0).round() as u16) << 6).to_le_bytes().to_vec(),
    };
    let luma: Vec<u8> = (0..BOARD.height)
        .flat_map(|y| (0..BOARD.width).map(move |x| (x, y)))
        .flat_map(|(x, y)| write(16.0 + 219.0 * signal_of(nits(x, y))))
        .collect();
    let samples = (BOARD.width * BOARD.height / 2) as usize;

    let colour = write(128.0).repeat(samples);

    renderer
        .picture_in_yuv(BOARD, format, [&luma, &colour])
        .unwrap()
}

fn begun(renderer: &Renderer, picture: &Picture, seen: Seen, stored: Stored) -> Measuring {
    let mut measuring = renderer.meter().unwrap().measuring().unwrap();

    measuring.begin(picture, seen, &PQ, stored).unwrap();
    measuring
}

fn counts_of(mut measuring: Measuring) -> LightCounts {
    for _ in 0..10_000 {
        if let Some(counts) = measuring.counted().unwrap() {
            return counts;
        }

        thread::sleep(Duration::from_millis(1));
    }

    panic!("the light was never told");
}

fn measured(renderer: &Renderer, picture: &Picture, seen: Seen, stored: Stored) -> LightCounts {
    counts_of(begun(renderer, picture, seen, stored))
}

fn is_told(counts: &LightCounts, nits: f64) {
    const A_STEP: f64 = 1.0 / LIGHT_STEPS as f64;

    let told = signal_of(counts.brightest() * WHITE);
    let wanted = signal_of(nits);

    assert!(
        (wanted - 0.006..=wanted + A_STEP + 0.006).contains(&told),
        "{} is not {nits}",
        counts.brightest() * WHITE
    );
}

fn film(coefficients: Coefficients) -> Stored {
    Stored {
        range: Range::Limited,
        yuv: Some(Yuv {
            coefficients,
            chroma: Chroma::Left,
        }),
        ..Stored::AS_USUAL
    }
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn the_light_of_known_pictures_is_measured_in_every_way_they_are_written() {
    type Nits = fn(i32, i32) -> f64;
    type Made = fn(&Renderer, Nits) -> Picture;

    const WAYS: [(Made, Option<Coefficients>); 4] = [
        (|renderer, nits| in_ten_bits(renderer, nits), None),
        (|renderer, nits| in_half_floats(renderer, nits), None),
        (
            |renderer, nits| in_yuv(renderer, DmaBuf::NV12, nits),
            Some(Coefficients::Bt709),
        ),
        (
            |renderer, nits| in_yuv(renderer, DmaBuf::P010, nits),
            Some(Coefficients::Bt2020),
        ),
    ];
    const KNOWN: [(Nits, f64); 6] = [
        (|_, _| 0.0, 0.0),
        (|_, _| 50.0, 50.0),
        (|_, _| 203.0, 203.0),
        (|x, _| if x < 80 { 100.0 } else { 1000.0 }, 1000.0),
        (|x, y| if x < 8 && y < 8 { 4000.0 } else { 5.0 }, 4000.0),
        (
            |x, y| if (x, y) == (70, 40) { 9000.0 } else { 100.0 },
            100.0,
        ),
    ];

    let renderer = Renderer::open_to_draw().unwrap();

    for (made, coefficients) in WAYS {
        let stored = coefficients.map_or(Stored::AS_USUAL, film);

        for (nits, brightest) in KNOWN {
            let counts = measured(&renderer, &made(&renderer, nits), Seen::WHOLE, stored);

            assert_eq!(counts.total(), (BOARD.width * BOARD.height) as u64);

            is_told(&counts, brightest);
        }
    }
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_colour_is_as_bright_as_its_greatest_channel_in_working_light() {
    let renderer = Renderer::open_to_draw().unwrap();

    for (primaries, nits) in [
        (Primaries::BT2020, [100.0, 2000.0, 30.0]),
        (Primaries::DISPLAY_P3, [1500.0, 20.0, 400.0]),
    ] {
        let colours = Described { primaries, ..PQ };
        let signal = nits.map(signal_of);

        let picture = filled(&renderer, BOARD, Depth::Half, |_, _| {
            pack_half(signal).to_vec()
        });
        let mut measuring = renderer.meter().unwrap().measuring().unwrap();
        let brightest = colours
            .into_light()
            .unwrap()
            .applied_to(colours.signal.decoded(signal))
            .into_iter()
            .fold(0.0, f64::max);

        measuring
            .begin(&picture, Seen::WHOLE, &colours, Stored::AS_USUAL)
            .unwrap();

        is_told(&counts_of(measuring), brightest * WHITE);
    }
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn linear_light_in_half_floats_is_counted_as_it_is_past_1_and_below_0() {
    let renderer = Renderer::open_to_draw().unwrap();

    for signal in [
        [0.5; 3],
        [2.5375; 3],
        [12.5; 3],
        [125.0; 3],
        [-0.5, 10.0, -0.2],
        [-1.0; 3],
    ] {
        let picture = filled(&renderer, BOARD, Depth::Half, |_, _| {
            pack_half(signal).to_vec()
        });
        let mut measuring = renderer.meter().unwrap().measuring().unwrap();
        let brightest = SCRGB
            .into_light()
            .unwrap()
            .applied_to(signal)
            .into_iter()
            .fold(0.0, f64::max);

        measuring
            .begin(&picture, Seen::WHOLE, &SCRGB, Stored::AS_USUAL)
            .unwrap();

        is_told(&counts_of(measuring), brightest * WHITE);
    }
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_clear_picture_is_as_bright_as_what_it_would_cover_with() {
    let renderer = Renderer::open_to_draw().unwrap();
    let half_clear = |alpha: Alpha| {
        let signal = match alpha {
            Alpha::Electrical => signal_of(1000.0) / 2.0,
            Alpha::Optical => signal_of(500.0),
            Alpha::Straight => signal_of(1000.0),
        };
        let picture = filled(&renderer, BOARD, Depth::Half, |_, _| {
            let mut pixel = pack_half([signal; 3]);

            pixel[6..].copy_from_slice(&0x3800_u16.to_le_bytes());
            pixel.to_vec()
        });
        let stored = Stored {
            alpha,
            ..Stored::AS_USUAL
        };

        measured(&renderer, &picture, Seen::WHOLE, stored)
    };

    for alpha in [Alpha::Electrical, Alpha::Optical, Alpha::Straight] {
        is_told(&half_clear(alpha), 1000.0);
    }

    let clear = filled(&renderer, BOARD, Depth::Half, |_, _| vec![0; 8]);

    is_told(
        &measured(&renderer, &clear, Seen::WHOLE, Stored::AS_USUAL),
        0.0,
    );
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn only_what_is_seen_of_a_picture_is_measured() {
    let renderer = Renderer::open_to_draw().unwrap();
    let nits = |x: i32, _: i32| if x < 40 { 4000.0 } else { 100.0 };
    let right = Seen::WHOLE.cut([0.25, 1.0], [0.0, 1.0]);

    for (picture, stored) in [
        (in_ten_bits(&renderer, nits), Stored::AS_USUAL),
        (
            in_yuv(&renderer, DmaBuf::P010, nits),
            film(Coefficients::Bt2020),
        ),
    ] {
        is_told(&measured(&renderer, &picture, Seen::WHOLE, stored), 4000.0);
        is_told(&measured(&renderer, &picture, right, stored), 100.0);
    }
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_picture_of_4k_is_thinned_out_and_a_lamp_in_it_is_still_found() {
    const LARGE: Size = Size {
        width: 3840,
        height: 2160,
    };

    let renderer = Renderer::open_to_draw().unwrap();
    let [bright, dim] = [3000.0, 80.0].map(|nits| pack_ten([signal_of(nits); 3]));

    let picture = filled(&renderer, LARGE, Depth::Ten, |x, y| {
        let is_lit = (1000..1064).contains(&x) && (700..764).contains(&y);

        if is_lit { bright } else { dim }.to_vec()
    });
    let counts = measured(&renderer, &picture, Seen::WHOLE, Stored::AS_USUAL);

    assert_eq!(counts.total(), 512 * 288);

    is_told(&counts, 3000.0);
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn one_that_measures_takes_no_other_picture_until_it_has_told() {
    let renderer = Renderer::open_to_draw().unwrap();
    let [dim, bright] = [100.0, 2000.0].map(|nits| in_ten_bits(&renderer, move |_, _| nits));

    let mut measuring = begun(&renderer, &dim, Seen::WHOLE, Stored::AS_USUAL);

    let refused = measuring.begin(&bright, Seen::WHOLE, &PQ, Stored::AS_USUAL);

    assert!(matches!(
        refused,
        Err(Error::Vulkan(vde_vk::Error::StillMeasuring))
    ));

    let mut told = None;

    while told.is_none() {
        told = measuring.counted().unwrap();
        thread::yield_now();
    }

    is_told(&told.unwrap(), 100.0);

    assert_eq!(measuring.counted().unwrap(), None);

    measuring
        .begin(&bright, Seen::WHOLE, &PQ, Stored::AS_USUAL)
        .unwrap();
    is_told(&counts_of(measuring), 2000.0);
}

fn drawn(renderer: &Renderer, picture: &Picture, colours: Described) -> Vec<u8> {
    let mut canvas = renderer
        .canvas_to_read(Onto::plain(BOARD), &Display::SRGB)
        .unwrap();
    let mut scene = Scene::default();

    scene.image(Image {
        area: Rect::new(0, 0, BOARD.width, BOARD.height),
        seen: Seen::WHOLE,
        picture: picture.clone(),
        opacity: 1.0,
        colours,
        stored: Stored::AS_USUAL,
        is_opaque: false,
    });
    canvas.draw_to_read(&scene).unwrap();
    canvas.read().unwrap().unwrap().to_vec()
}

fn shown_as(drawn: &[u8], x: usize) -> u8 {
    unpack_eight(drawn, BOARD.width as usize, x, 45)[1]
}

fn once_measured(renderer: &Renderer, picture: &Picture) -> Described {
    let counts = measured(renderer, picture, Seen::WHOLE, Stored::AS_USUAL);

    PQ.reaching(FollowedLight::since(counts, Duration::ZERO).most_light())
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn what_is_past_1000_nits_is_told_apart_on_srgb_once_it_is_measured() {
    let renderer = Renderer::open_to_draw().unwrap();
    let picture = in_ten_bits(&renderer, |x, _| if x < 80 { 1000.0 } else { 4000.0 });

    let before = drawn(&renderer, &picture, PQ);
    let after = drawn(&renderer, &picture, once_measured(&renderer, &picture));

    assert_eq!([40, 120].map(|x| shown_as(&before, x)), [255; 2]);

    let [dimmer, brighter] = [40, 120].map(|x| shown_as(&after, x));

    assert!(dimmer + 2 < brighter, "{dimmer} {brighter}");
    assert!(brighter >= 254, "{brighter}");
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_picture_that_reaches_only_white_keeps_its_white_once_it_is_measured() {
    let renderer = Renderer::open_to_draw().unwrap();
    let picture = in_ten_bits(&renderer, |x, _| if x < 80 { 20.0 } else { 203.0 });

    let before = drawn(&renderer, &picture, PQ);
    let after = drawn(&renderer, &picture, once_measured(&renderer, &picture));

    assert!(shown_as(&before, 120) < 240);
    assert_eq!(shown_as(&after, 120), 255);
    assert_eq!(shown_as(&after, 40), shown_as(&before, 40));
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_picture_that_says_its_light_is_drawn_by_what_it_says_and_nothing_else() {
    let renderer = Renderer::open_to_draw().unwrap();
    let nits = |x: i32, _: i32| 10f64.powf(f64::from(x) / 40.0);

    let picture = in_ten_bits(&renderer, nits);

    for brightest in [400.0, 1000.0, 4000.0] {
        let said = Described {
            brightest: Some(brightest),
            ..PQ
        };
        let rolls = RollOff::between(brightest / WHITE, 1.0).unwrap();

        let shown = drawn(&renderer, &picture, said);

        for x in (0..BOARD.width).step_by(7) {
            let light = Signal::Pq.decoded([(signal_of(nits(x, 0)) * 1023.0).round() / 1023.0; 3]);
            let rolled = rolls.rolled(light[0] * 10_000.0 / WHITE);
            let wanted = Transfer::REFERENCE.encoded(rolled.min(1.0)) * 255.0;
            let found = f64::from(shown_as(&shown, x as usize));

            assert!((found - wanted).abs() <= 1.0, "{x}: {found} {wanted}");
        }

        if brightest == 1000.0 {
            assert_eq!(shown, drawn(&renderer, &picture, PQ));
        }
    }
}
