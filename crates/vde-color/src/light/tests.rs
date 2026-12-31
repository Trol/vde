use std::time::Duration;

use super::{FollowedLight, LIGHT_STEPS, LightCounts, light_at, looks_otherwise};
use crate::{
    Described, Nits, Primaries, RollOff, Signal,
    described::{NITS_OF_A_WHITE, PQ_PEAK_NITS},
    transfer::pq_encoded,
};

const RATES: [u32; 3] = [24, 60, 144];
const PIXELS: u32 = 100_000;

fn signal_of(nits: f64) -> f64 {
    pq_encoded(nits / PQ_PEAK_NITS)
}

fn counted(patches: &[(f64, u32)]) -> LightCounts {
    let mut counts = Box::new([0; LIGHT_STEPS]);

    for (nits, pixels) in patches {
        let step = (signal_of(*nits) * LIGHT_STEPS as f64) as usize;

        counts[step.min(LIGHT_STEPS - 1)] += pixels;
    }

    LightCounts::new(counts)
}

fn plain(nits: f64) -> LightCounts {
    counted(&[(nits, PIXELS)])
}

fn lamp(nits: f64) -> LightCounts {
    counted(&[(20.0, PIXELS * 9 / 10), (nits, PIXELS / 10)])
}

fn nits_of(followed: &FollowedLight) -> f64 {
    followed.most_light() * NITS_OF_A_WHITE
}

fn is_about(found: f64, wanted: f64) {
    assert!(
        (found / wanted - 1.0).abs() < 0.05,
        "{found} is not about {wanted}"
    );
}

fn shown_at(rate: u32, until: f64, film: impl Fn(f64) -> LightCounts) -> Vec<(f64, f64)> {
    let mut followed = FollowedLight::since(film(0.0), Duration::ZERO);

    let mut seen = vec![(0.0, nits_of(&followed))];

    for picture in 1..=(until * f64::from(rate)) as u32 {
        let at = Duration::from_secs(u64::from(picture)) / rate;

        followed.follow(film(at.as_secs_f64()), at);
        seen.push((at.as_secs_f64(), nits_of(&followed)));
    }

    seen
}

fn at(seen: &[(f64, f64)], second: f64) -> f64 {
    seen.iter()
        .rev()
        .find(|(at, _)| *at <= second + 1e-6)
        .unwrap()
        .1
}

#[test]
fn the_brightest_light_is_never_told_too_low_and_hardly_too_high() {
    for nits in [1.0, 50.0, 203.0, 1000.0, 4000.0, 9999.0] {
        let told = plain(nits).brightest() * NITS_OF_A_WHITE;

        assert!(told >= nits, "{told} {nits}");

        is_about(told, nits);
    }

    assert!(plain(0.0).brightest() < 1e-5);
    assert_eq!(counted(&[]).brightest(), 0.0);
}

#[test]
fn a_speck_does_not_decide_and_a_lamp_does() {
    let speck = counted(&[(100.0, PIXELS), (8000.0, PIXELS / 6000)]);
    let lamp = counted(&[(100.0, PIXELS), (8000.0, PIXELS / 4000)]);

    is_about(speck.brightest() * NITS_OF_A_WHITE, 100.0);
    is_about(lamp.brightest() * NITS_OF_A_WHITE, 8000.0);
}

#[test]
fn a_picture_that_reaches_white_is_not_rolled_off_and_one_past_it_is() {
    let film = Described {
        primaries: Primaries::BT2020,
        signal: Signal::Pq,
        nits: Signal::Pq.usual_nits(),
        brightest: None,
        target: None,
    };
    let rolled_by = |nits| {
        let followed = FollowedLight::since(plain(nits), Duration::ZERO);

        RollOff::between(film.reaching(followed.most_light()).most_light(), 1.0)
    };

    assert_eq!(rolled_by(50.0), None);
    assert_eq!(rolled_by(203.0), None);

    let rolled = rolled_by(4000.0).unwrap();
    let [dimmer, brighter] = [1000.0, 4000.0].map(|nits| rolled.rolled(nits / NITS_OF_A_WHITE));

    assert!(rolled.from >= signal_of(4000.0));
    assert!(dimmer < brighter - 2.0 / 255.0, "{dimmer} {brighter}");
}

#[test]
fn pq_that_says_nothing_of_its_light_and_could_pass_the_screen_is_measured() {
    let film = Described {
        primaries: Primaries::BT2020,
        signal: Signal::Pq,
        nits: Signal::Pq.usual_nits(),
        brightest: None,
        target: None,
    };
    let said = film.reaching(2.0);
    let hlg = Described {
        signal: Signal::Hlg,
        ..film
    };

    assert!(film.has_to_be_measured_for(1.0));
    assert!(film.has_to_be_measured_for(1000.0 / 203.0));
    assert!(!film.has_to_be_measured_for(PQ_PEAK_NITS / NITS_OF_A_WHITE));
    assert!(!film.has_to_be_measured_for(f64::INFINITY));
    assert!(!said.has_to_be_measured_for(1.0));
    assert!(!hlg.has_to_be_measured_for(1.0));
    assert!(!Described::SRGB.has_to_be_measured_for(1.0));
}

#[test]
fn linear_light_that_says_nothing_of_its_light_is_measured_as_it_has_no_brightest() {
    let windows = Described {
        primaries: Primaries::BT709,
        signal: Signal::Linear,
        nits: Nits {
            white: NITS_OF_A_WHITE,
            ..Signal::Linear.usual_nits()
        },
        brightest: None,
        target: None,
    };
    let linear = Described {
        nits: Signal::Linear.usual_nits(),
        ..windows
    };
    let bright = Described {
        nits: Nits {
            most: 10_000.0,
            ..windows.nits
        },
        ..windows
    };

    for written in [windows, linear, bright] {
        assert!(written.has_to_be_measured_for(1.0));
        assert!(written.has_to_be_measured_for(PQ_PEAK_NITS / NITS_OF_A_WHITE));
        assert!(!written.has_to_be_measured_for(f64::INFINITY));
        assert!(!written.reaching(2.0).has_to_be_measured_for(1.0));
    }

    assert_eq!(windows.most_light(), 1000.0 / NITS_OF_A_WHITE);
    assert_eq!(linear.most_light(), 1.0);
    assert_eq!(bright.most_light(), 1000.0 / NITS_OF_A_WHITE);
}

#[test]
fn a_rise_is_followed_at_once_at_every_rate() {
    for rate in RATES {
        let seen = shown_at(rate, 3.0, |at| {
            lamp(200.0 + 3800.0 * ((at - 1.0) / 1.0).clamp(0.0, 1.0))
        });

        for (at, nits) in &seen {
            let shown = 200.0 + 3800.0 * (at - 1.0).clamp(0.0, 1.0);

            assert!(*nits >= shown, "{rate} {at} {nits}");

            is_about(*nits, shown);
        }
    }
}

#[test]
fn a_fade_is_held_for_a_second_and_then_followed_slowly_the_same_at_every_rate() {
    let films = RATES.map(|rate| {
        shown_at(rate, 8.0, |at| {
            lamp(if at < 2.0 {
                4000.0
            } else {
                4000.0 - 3700.0 * (at - 2.0).min(1.0)
            })
        })
    });

    for seen in &films {
        is_about(at(seen, 2.9), 4000.0);
        is_about(at(seen, 8.0), 300.0);

        for pair in seen.windows(2) {
            assert!(pair[1].1 <= pair[0].1, "{pair:?}");
            assert!(pair[1].1 > pair[0].1 * 0.9, "{pair:?}");
        }
    }

    for tenth in 0..80 {
        let second = f64::from(tenth) / 10.0;
        let [slow, usual, fast] = [0, 1, 2].map(|film| at(&films[film], second));

        assert!((slow / fast - 1.0).abs() < 0.07, "{second} {slow} {fast}");
        assert!((usual / fast - 1.0).abs() < 0.07, "{second} {usual} {fast}");
    }
}

#[test]
fn a_cut_is_followed_at_once_and_a_lamp_that_goes_out_is_not_a_cut() {
    for rate in RATES {
        let cut = shown_at(rate, 4.0, |at| plain(if at < 2.0 { 4000.0 } else { 150.0 }));
        let out = shown_at(rate, 4.0, |at| lamp(if at < 2.0 { 4000.0 } else { 150.0 }));

        is_about(at(&cut, 1.99), 4000.0);
        is_about(at(&cut, 2.0), 150.0);
        is_about(at(&out, 2.5), 4000.0);
    }
}

#[test]
fn a_fade_however_quick_is_a_cut_at_every_rate_or_at_none() {
    let is_followed_at_once = |lasts: f64| {
        RATES.map(|rate| {
            let seen = shown_at(rate, 2.0 + lasts, |at| {
                let share = ((at - 1.0) / lasts).clamp(0.0, 1.0);
                let nits = 10f64.powf(3.6 - 1.6 * share);

                plain(nits)
            });

            at(&seen, 1.0 + lasts + 0.05) < 1000.0
        })
    };

    assert_eq!(is_followed_at_once(0.01), [true; 3]);
    assert_eq!(is_followed_at_once(0.5), [false; 3]);
    assert_eq!(is_followed_at_once(2.0), [false; 3]);
}

#[test]
fn a_flicker_between_two_levels_does_not_pump() {
    for rate in RATES {
        for a_second in [2.0, 4.0, 10.0] {
            let seen = shown_at(rate, 10.0, |at| {
                plain(if (at * a_second * 2.0 + 1e-6) as u32 % 2 == 0 {
                    2000.0
                } else {
                    150.0
                })
            });

            let falls = seen
                .windows(2)
                .filter(|pair| pair[1].1 < pair[0].1 * 0.99)
                .count();

            assert!(falls <= 1, "{rate} {a_second} {falls}");
            assert!(
                seen.iter()
                    .filter(|(at, _)| *at > 1.0)
                    .all(|(_, nits)| *nits >= 2000.0)
            );
        }
    }
}

#[test]
fn noise_at_the_top_changes_nothing() {
    let seen = shown_at(60, 5.0, |at| {
        lamp(if (at * 60.0).round() as u32 % 7 == 0 {
            1000.0
        } else {
            985.0
        })
    });

    assert!(seen.iter().all(|(_, nits)| *nits == seen[0].1));
}

#[test]
fn a_picture_that_stands_still_settles_on_its_own_light_once() {
    let second = Duration::from_secs(1);
    let mut followed = FollowedLight::since(lamp(4000.0), Duration::ZERO);

    assert_eq!(followed.settles_at(), None);

    followed.follow(lamp(250.0), second);
    is_about(nits_of(&followed), 4000.0);

    assert_eq!(followed.settles_at(), Some(2 * second));

    followed.settle(second * 3 / 2);
    is_about(nits_of(&followed), 4000.0);
    followed.settle(2 * second);
    is_about(nits_of(&followed), 250.0);

    assert_eq!(followed.settles_at(), None);
}

#[test]
fn a_change_counts_only_where_it_is_seen_past_what_the_screen_has_room_for() {
    let [white, usual, bright] = [1.0, 5.0, 20.0];

    assert!(looks_otherwise(usual, white, 1.0));
    assert!(looks_otherwise(usual, bright, 1.0));
    assert!(!looks_otherwise(0.1, white, 1.0));
    assert!(!looks_otherwise(usual, usual * 1.04, 1.0));
    assert!(!looks_otherwise(usual, white, usual));
    assert!(!looks_otherwise(usual, bright, f64::INFINITY));
}

#[test]
fn a_step_of_light_is_too_small_to_see() {
    let white = signal_of(NITS_OF_A_WHITE);

    assert!(light_at(white + 1.0 / LIGHT_STEPS as f64) < 1.05);
}
