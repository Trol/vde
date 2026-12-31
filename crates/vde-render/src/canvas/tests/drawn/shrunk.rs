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

fn is_all_over(
    renderer: &Renderer,
    picture: Picture,
    colours: Described,
    stored: Stored,
    wanted: f64,
) {
    let area = Rect::new(0, 0, SHOWN.width, SHOWN.height);
    let onto = Onto {
        depth: Depth::Half,
        ..Onto::plain(SHOWN)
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
    });
    canvas.draw_to_read(&scene).unwrap();

    let bytes = canvas.read().unwrap().unwrap();
    let width = SHOWN.width as usize;

    for y in 0..SHOWN.height as usize {
        for x in 0..width {
            let found = unpack_half(bytes, width, x, y);

            assert!(
                found.iter().all(|light| (light - wanted).abs() < 0.005),
                "{x} {y} of {stored:?}: {found:?} is not {wanted}"
            );
        }
    }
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
