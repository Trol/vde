use vde_core::Size;
use vde_stream::{Colours, Look, Nits, Offer, Picture, Pixel};
use vde_wayland::{Depth, Gamut, Light, Writing};

use super::{is_to_be_offered, nits_of, offered, wanted, writing};

const SRGB_MEASURED: [(i32, i32); 3] = [(648_500, 334_900), (309_500, 615_200), (150_500, 57_200)];
const DISPLAY_P3: [(i32, i32); 3] = [(680_000, 320_000), (265_000, 690_000), (150_000, 60_000)];
const BT2020: [(i32, i32); 3] = [(708_000, 292_000), (170_000, 797_000), (131_000, 46_000)];

fn light(is_hdr: bool, [red, green, blue]: [(i32, i32); 3]) -> Light {
    Light {
        is_hdr,
        white_nits: 203,
        brightest_nits: 1000,
        red,
        green,
        blue,
    }
}

const PQ: (Pixel, Colours) = (Pixel::Xrgb210, Colours::PQ);
const LINEAR: (Pixel, Colours) = (Pixel::RgbaF16, Colours::LINEAR);
const P3: (Pixel, Colours) = (Pixel::Xrgb210, Colours::P3);
const PLAIN: (Pixel, Colours) = (Pixel::Bgrx, Colours::SRGB);

#[test]
fn a_screen_of_srgb_is_offered_in_srgb_alone() {
    let srgb = light(false, SRGB_MEASURED);

    assert_eq!(wanted(Some(&srgb)), [PLAIN]);
}

#[test]
fn a_wide_screen_without_hdr_is_offered_in_linear_light_and_p3_before_srgb() {
    for corners in [DISPLAY_P3, BT2020] {
        assert_eq!(wanted(Some(&light(false, corners))), [LINEAR, P3, PLAIN]);
    }
}

#[test]
fn a_screen_that_shows_hdr_is_offered_in_pq_first() {
    assert_eq!(wanted(Some(&light(true, BT2020))), [PQ, LINEAR, P3, PLAIN]);
    assert_eq!(
        wanted(Some(&light(true, SRGB_MEASURED))),
        [PQ, LINEAR, PLAIN]
    );
}

#[test]
fn a_compositor_that_tells_no_light_is_offered_in_srgb_alone() {
    assert_eq!(wanted(None), [PLAIN]);
}

#[test]
fn a_look_is_offered_only_when_the_session_offers_its_pixels_somewhere() {
    let all = wanted(Some(&light(true, BT2020)));
    let looks = offered(&all, |depth| match depth {
        Depth::Eight => (vec![7], true),
        Depth::Ten => (vec![9], false),
        Depth::Half => (Vec::new(), false),
    });
    let look = |(pixel, colours), modifiers: &[u64], is_in_memory| Look {
        pixel,
        colours,
        modifiers: modifiers.to_vec(),
        is_in_memory,
    };

    assert_eq!(
        looks,
        [
            look(PQ, &[9], false),
            look(P3, &[9], false),
            look(PLAIN, &[7], true),
        ]
    );
}

#[test]
fn the_colours_agreed_on_are_those_the_compositor_is_told_to_write() {
    let light = light(true, BT2020);

    assert_eq!(
        writing(Colours::PQ, &light),
        Writing::Pq {
            white_nits: 203,
            brightest_nits: 1000,
        }
    );
    assert_eq!(
        writing(Colours::LINEAR, &light),
        Writing::Linear(Gamut::Bt2020)
    );
    assert_eq!(
        writing(Colours::P3, &light),
        Writing::Srgb(Gamut::DisplayP3)
    );
    assert_eq!(writing(Colours::SRGB, &light), Writing::Srgb(Gamut::Bt709));
}

#[test]
fn nits_the_compositor_would_refuse_are_brought_within_bounds() {
    let of = |white_nits, brightest_nits| {
        nits_of(&Light {
            white_nits,
            brightest_nits,
            ..Light::default()
        })
    };
    let nits = |white, brightest| Nits { white, brightest };

    assert_eq!(of(0, 0), nits(1, 1));
    assert_eq!(of(400, 100), nits(400, 400));
    assert_eq!(of(20_000, 50_000), nits(10_000, 10_000));
    assert_eq!(of(203, 1000), nits(203, 1000));
}

fn offer(looks: &[((Pixel, Colours), u64)], width: i32) -> Offer {
    Offer {
        size: Size { width, height: 1 },
        looks: looks
            .iter()
            .map(|&((pixel, colours), modifier)| Look {
                pixel,
                colours,
                modifiers: vec![modifier],
                is_in_memory: true,
            })
            .collect(),
        at_most_a_second: 60,
    }
}

#[test]
fn what_runs_is_not_offered_anew_because_the_light_changed() {
    let running = offer(&[(PQ, 1), (PLAIN, 2)], 8);
    let agreed = Picture {
        size: running.size,
        pixel: Pixel::Xrgb210,
        colours: Colours::PQ,
        modifier: None,
        at_most_a_second: None,
    };
    let dimmed = offer(&[(PLAIN, 2)], 8);
    let widened = offer(&[(PQ, 1), (P3, 1), (PLAIN, 2)], 8);
    let resized = offer(&[(PQ, 1), (PLAIN, 2)], 9);
    let relaid = offer(&[(PQ, 3), (PLAIN, 2)], 8);

    for (new, anew_when_running, anew_when_idle) in [
        (&running, false, false),
        (&dimmed, false, true),
        (&widened, false, true),
        (&resized, true, true),
        (&relaid, true, true),
    ] {
        assert_eq!(
            is_to_be_offered(Some(&agreed), &running, new),
            anew_when_running
        );
        assert_eq!(is_to_be_offered(None, &running, new), anew_when_idle);
    }
}
