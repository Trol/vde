use vde_stream::{Colours, Look, Nits, Pixel};
use vde_wayland::{Depth, Gamut, Light, ToCast, Writing};

use super::{nits_of, offered, wanted, writing};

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
const SEE_THROUGH: (Pixel, Colours) = (Pixel::Bgra, Colours::SRGB);

fn screen() -> ToCast {
    ToCast::Screen("DP-1".to_owned())
}

fn window() -> ToCast {
    ToCast::Window("vde-3-7".to_owned())
}

#[test]
fn a_screen_of_srgb_is_offered_in_srgb_alone() {
    let srgb = light(false, SRGB_MEASURED);

    assert_eq!(wanted(Some(&srgb), &screen(), None), [PLAIN]);
}

#[test]
fn a_wide_screen_without_hdr_is_offered_in_linear_light_and_p3_before_srgb() {
    for corners in [DISPLAY_P3, BT2020] {
        assert_eq!(
            wanted(Some(&light(false, corners)), &screen(), None),
            [LINEAR, P3, PLAIN]
        );
    }
}

#[test]
fn a_screen_that_shows_hdr_is_offered_in_pq_first() {
    assert_eq!(
        wanted(Some(&light(true, BT2020)), &screen(), None),
        [PQ, LINEAR, P3, PLAIN]
    );
    assert_eq!(
        wanted(Some(&light(true, SRGB_MEASURED)), &screen(), None),
        [PQ, LINEAR, PLAIN]
    );
}

#[test]
fn a_compositor_that_tells_no_light_is_offered_in_srgb_alone() {
    assert_eq!(wanted(None, &screen(), None), [PLAIN]);
}

#[test]
fn a_look_is_offered_only_when_the_session_offers_its_pixels_somewhere() {
    let all = wanted(Some(&light(true, BT2020)), &screen(), None);
    let looks = offered(&all, |depth| match depth {
        Depth::Eight | Depth::EightSeeThrough => (vec![7], true),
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

#[test]
fn the_look_agreed_on_stays_at_its_place_where_a_new_film_would_not_be_offered_it() {
    let srgb = light(false, SRGB_MEASURED);
    let hdr = light(true, SRGB_MEASURED);

    assert_eq!(wanted(Some(&srgb), &screen(), Some(PQ)), [PQ, PLAIN]);
    assert_eq!(
        wanted(Some(&srgb), &screen(), Some(LINEAR)),
        [LINEAR, PLAIN]
    );
    assert_eq!(wanted(Some(&srgb), &screen(), Some(P3)), [P3, PLAIN]);
    assert_eq!(
        wanted(Some(&hdr), &screen(), Some(P3)),
        [PQ, LINEAR, P3, PLAIN]
    );
    assert_eq!(
        wanted(Some(&hdr), &screen(), Some(PLAIN)),
        [PQ, LINEAR, PLAIN]
    );
    assert_eq!(wanted(None, &screen(), Some(P3)), [P3, PLAIN]);
}

#[test]
fn a_window_is_offered_with_its_alpha_right_before_without() {
    let srgb = light(false, SRGB_MEASURED);
    let hdr = light(true, BT2020);

    assert_eq!(wanted(Some(&srgb), &window(), None), [SEE_THROUGH, PLAIN]);
    assert_eq!(
        wanted(Some(&hdr), &window(), None),
        [PQ, LINEAR, P3, SEE_THROUGH, PLAIN]
    );
    assert_eq!(wanted(None, &window(), None), [SEE_THROUGH, PLAIN]);
    assert_eq!(
        wanted(Some(&srgb), &window(), Some(PQ)),
        [PQ, SEE_THROUGH, PLAIN]
    );
}

#[test]
fn a_screen_is_never_offered_with_alpha() {
    for is_hdr in [false, true] {
        for corners in [SRGB_MEASURED, DISPLAY_P3, BT2020] {
            let looks = wanted(Some(&light(is_hdr, corners)), &screen(), None);

            assert!(!looks.contains(&SEE_THROUGH), "{looks:?}");
        }
    }
}
