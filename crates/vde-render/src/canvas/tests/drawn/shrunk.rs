use vde_color::{
    Alpha, Chroma, Coefficients, Described, Display, Primaries, Range, Signal, Stored, Transfer,
    Yuv,
};
use vde_core::{DmaBuf, Rect, Seen, Size};
use vde_vk::{Depth, Onto};

use super::{pack_ten, unpack_half};
use crate::{Image, Picture, Renderer, Scene};

const BOARD: Size = Size {
    width: 64,
    height: 64,
};
const SHOWN: Size = Size {
    width: 16,
    height: 16,
};
const WHITE_NITS: f64 = 203.0;
const PQ: Described = Described {
    primaries: Primaries::BT2020,
    signal: Signal::Pq,
    nits: Signal::Pq.usual_nits(),
    brightest: None,
    target: None,
};

fn checkered<const N: usize>(of: [[u8; N]; 2]) -> Vec<u8> {
    (0..BOARD.height)
        .flat_map(|y| (0..BOARD.width).map(move |x| (x + y) as usize % 2))
        .flat_map(|which| of[which])
        .collect()
}

fn filled(renderer: &Renderer, depth: Depth, bytes: &[u8]) -> Picture {
    let picture = renderer.picture_in(BOARD, depth, true).unwrap();

    picture
        .fill(
            BOARD.width as u32 * depth.bytes_of_a_pixel() as u32,
            |into| {
                into.copy_from_slice(bytes);
                Ok(())
            },
        )
        .unwrap();
    picture
}

fn lights_of(
    renderer: &Renderer,
    picture: Picture,
    shown: Size,
    colours: Described,
    stored: Stored,
) -> Vec<[f64; 3]> {
    let area = Rect::new(0, 0, shown.width, shown.height);
    let onto = Onto {
        depth: Depth::Half,
        ..Onto::plain(shown)
    };

    let mut canvas = renderer
        .canvas_to_read(onto, &Display::linear(Primaries::BT2020))
        .unwrap();
    let mut scene = Scene::default();

    scene.image(Image {
        area,
        seen: Seen::WHOLE,
        picture,
        opacity: 1.0,
        colours,
        stored,
        is_opaque: false,
    });
    canvas.draw_to_read(&scene).unwrap();

    let bytes = canvas.read().unwrap().unwrap();
    let [width, height] = [shown.width as usize, shown.height as usize];

    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| unpack_half(bytes, width, x, y))
        .collect()
}

fn is_all_over(
    renderer: &Renderer,
    picture: Picture,
    colours: Described,
    stored: Stored,
    wanted: f64,
) {
    let lights = lights_of(renderer, picture, SHOWN, colours, stored);

    for (at, found) in lights.iter().enumerate() {
        assert!(
            found.iter().all(|light| (light - wanted).abs() < 0.005),
            "{at} of {stored:?}: {found:?} is not {wanted}"
        );
    }
}

fn mean_light_of(renderer: &Renderer, picture: &Picture, side: i32, stored: Stored) -> f64 {
    let shown = Size {
        width: side,
        height: side,
    };
    let lights = lights_of(renderer, picture.clone(), shown, Described::SRGB, stored);

    lights.iter().map(|light| light[1]).sum::<f64>() / lights.len() as f64
}

fn checkerboard_in_each_way(renderer: &Renderer) -> [(Picture, Stored); 4] {
    let in_rgb = |alpha, dark| {
        let picture = filled(renderer, Depth::Eight, &checkered([[255; 4], dark]));
        let stored = Stored {
            alpha,
            ..Stored::AS_USUAL
        };

        (picture, stored)
    };
    let luma = checkered([[235], [16]]);
    let colour = vec![128; (BOARD.width * BOARD.height / 2) as usize];

    let in_yuv = renderer
        .picture_in_yuv(BOARD, DmaBuf::NV12, [&luma, &colour])
        .unwrap();
    let limited = Stored {
        range: Range::Limited,
        yuv: Some(Yuv {
            coefficients: Coefficients::Bt709,
            chroma: Chroma::Left,
        }),
        ..Stored::AS_USUAL
    };

    [
        in_rgb(Alpha::Electrical, [0, 0, 0, 255]),
        in_rgb(Alpha::Optical, [0; 4]),
        in_rgb(Alpha::Straight, [255, 255, 255, 0]),
        (in_yuv, limited),
    ]
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_checkerboard_at_a_quarter_of_its_size_gives_half_its_light() {
    const WHITE: [u8; 4] = [255; 4];

    let renderer = Renderer::open_to_draw().unwrap();

    for (alpha, dark) in [
        (Alpha::Electrical, [0, 0, 0, 255]),
        (Alpha::Electrical, [0; 4]),
        (Alpha::Optical, [0; 4]),
        (Alpha::Straight, [255, 255, 255, 0]),
    ] {
        let picture = filled(&renderer, Depth::Eight, &checkered([WHITE, dark]));
        let stored = Stored {
            alpha,
            ..Stored::AS_USUAL
        };

        is_all_over(&renderer, picture, Described::SRGB, stored, 0.5);
    }
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_checkerboard_in_yuv_at_a_quarter_of_its_size_gives_half_its_light() {
    let renderer = Renderer::open_to_draw().unwrap();

    let luma = checkered([[235], [16]]);
    let colour = vec![128; (BOARD.width * BOARD.height / 2) as usize];

    let picture = renderer
        .picture_in_yuv(BOARD, DmaBuf::NV12, [&luma, &colour])
        .unwrap();
    let stored = Stored {
        range: Range::Limited,
        yuv: Some(Yuv {
            coefficients: Coefficients::Bt709,
            chroma: Chroma::Left,
        }),
        ..Stored::AS_USUAL
    };

    is_all_over(&renderer, picture, Described::SRGB, stored, 0.5);
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_checkerboard_in_pq_at_a_quarter_of_its_size_gives_half_its_light() {
    const BRIGHT_NITS: f64 = 2.0 * WHITE_NITS;

    let renderer = Renderer::open_to_draw().unwrap();

    let bright = Transfer::Pq {
        white_nits: WHITE_NITS,
    }
    .encoded(BRIGHT_NITS / WHITE_NITS);
    let board = checkered([pack_ten([bright; 3]), pack_ten([0.0; 3])]);
    let picture = filled(&renderer, Depth::Ten, &board);

    is_all_over(&renderer, picture, PQ, Stored::AS_USUAL, 1.0);
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_checkerboard_shrunk_by_two_or_less_gives_half_its_light_on_average() {
    const HALF: i32 = 32;
    const TWO_THIRDS: i32 = 43;

    let renderer = Renderer::open_to_draw().unwrap();

    for (picture, stored) in checkerboard_in_each_way(&renderer) {
        for side in [HALF, TWO_THIRDS] {
            let mean = mean_light_of(&renderer, &picture, side, stored);

            assert!((mean - 0.5).abs() < 0.02, "{side} of {stored:?}: {mean}");
        }
    }
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_checkerboard_keeps_its_light_as_its_shrink_passes_two() {
    let renderer = Renderer::open_to_draw().unwrap();

    for (picture, stored) in checkerboard_in_each_way(&renderer) {
        let means = [33, 32, 31].map(|side| mean_light_of(&renderer, &picture, side, stored));

        assert!(
            means.iter().all(|mean| (mean - 0.5).abs() < 0.02),
            "{stored:?}: {means:?}"
        );
    }
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_checkerboard_shown_texel_for_texel_or_enlarged_is_mixed_in_its_signal() {
    let renderer = Renderer::open_to_draw().unwrap();

    let picture = filled(
        &renderer,
        Depth::Eight,
        &checkered([[255; 4], [0, 0, 0, 255]]),
    );
    let lights = |side| {
        let shown = Size {
            width: side,
            height: side,
        };

        lights_of(
            &renderer,
            picture.clone(),
            shown,
            Described::SRGB,
            Stored::AS_USUAL,
        )
    };
    let as_it_is = lights(BOARD.width);
    let enlarged = lights(2 * BOARD.width);

    assert!(
        as_it_is
            .iter()
            .all(|light| light[1] < 0.001 || light[1] > 0.999)
    );

    let between = Transfer::REFERENCE.decoded(0.625);
    let found = enlarged[2 * BOARD.width as usize + 1][1];

    assert!((found - between).abs() < 0.01, "{found} is not {between}");
}
