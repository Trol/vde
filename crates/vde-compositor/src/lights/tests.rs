use std::{
    cell::{Cell, RefCell},
    os::fd::BorrowedFd,
    rc::Rc,
    time::Duration,
};

use vde_color::{
    Described, Display, LIGHT_STEPS, LightCounts, Nits, Primaries, Signal, Stored, Transfer,
    looks_otherwise,
};
use vde_core::{Rect, Seen, Size};
use vde_pace::Refresh;
use vde_render::{Depth, Image, Meter, Onto, Picture, Renderer, Scene};

use super::{Gauge, Lights, Shown, Written};
use crate::{
    error::{Error, Result},
    rhythm::Rhythm,
    shell::{Haste, SurfaceId},
};

const FILM: SurfaceId = SurfaceId(1);
const OTHER: SurfaceId = SurfaceId(2);
const WHITE: f64 = 203.0;
const ROOM: f64 = 1.0;
const PERIOD: Duration = Duration::from_millis(10);
const PQ: Written = Written {
    colours: Described {
        primaries: Primaries::BT2020,
        signal: Signal::Pq,
        nits: Signal::Pq.usual_nits(),
        brightest: None,
        target: None,
    },
    stored: Stored::AS_USUAL,
};

const fn ms(count: u64) -> Duration {
    Duration::from_millis(count)
}

fn signal_of(nits: f64) -> f64 {
    Transfer::Pq { white_nits: WHITE }.encoded(nits / WHITE)
}

#[derive(Clone, Default)]
struct StandIn {
    is_busy: Rc<Cell<bool>>,
    is_broken: Rc<Cell<bool>>,
    asked: Rc<RefCell<Vec<(SurfaceId, u64)>>>,
}

struct Lamp {
    nits: f64,
    is_busy: Rc<Cell<bool>>,
}

impl Gauge for StandIn {
    type Picture = f64;
    type Measuring = Lamp;

    fn begun(&self, _: Option<Lamp>, shown: &Shown<'_, f64>) -> Result<Lamp> {
        if self.is_broken.get() {
            return Err(Error::Render(vde_render::Error::NoCorrection));
        }

        self.asked.borrow_mut().push((shown.surface, shown.number));

        Ok(Lamp {
            nits: *shown.picture,
            is_busy: Rc::clone(&self.is_busy),
        })
    }

    fn done(_: &Lamp) -> Option<BorrowedFd<'_>> {
        None
    }

    fn counted(lamp: &mut Lamp) -> Result<Option<LightCounts>> {
        if lamp.is_busy.get() {
            return Ok(None);
        }

        let mut counts = Box::new([0; LIGHT_STEPS]);
        let step = |nits| ((signal_of(nits) * LIGHT_STEPS as f64) as usize).min(LIGHT_STEPS - 1);

        counts[step(20.0)] += 90_000;
        counts[step(lamp.nits)] += 10_000;
        Ok(Some(LightCounts::new(counts)))
    }
}

struct Screen {
    rhythm: Rhythm,
    gauge: StandIn,
    lights: Lights<StandIn>,
    written: Written,
    shown: Option<(u64, f64)>,
    flips_at: Option<Duration>,
    drawn: Vec<f64>,
    now: Duration,
}

impl Screen {
    fn new(written: Written) -> Self {
        let gauge = StandIn::default();

        Self {
            rhythm: Rhythm::new(Refresh::Fixed { period: PERIOD }, Duration::ZERO),
            lights: Lights::measured_by(Some(gauge.clone())),
            gauge,
            written,
            shown: None,
            flips_at: None,
            drawn: Vec::new(),
            now: ms(1000),
        }
    }

    fn is_given(&mut self, number: u64, nits: f64) {
        self.shown = Some((number, nits));
        self.rhythm.has_changed();
    }

    fn colours(&self) -> Described {
        self.lights.colours_of(FILM, self.written)
    }

    fn reached(&self) -> f64 {
        self.colours().most_light() * WHITE
    }

    fn turn(&mut self) {
        if self.flips_at.is_some_and(|flips| flips <= self.now) {
            self.flips_at = None;
            self.rhythm.was_shown(self.now);
        }

        let is_seen = self
            .lights
            .hear(self.now)
            .iter()
            .any(|turn| looks_otherwise(turn.before, turn.after, ROOM));

        if is_seen {
            self.rhythm.has_changed();
        }

        let is_due = self
            .rhythm
            .starts(self.now)
            .is_some_and(|starts| starts <= self.now);

        if let Some((number, nits)) = self.shown.filter(|_| is_due) {
            self.drawn.push(self.reached());
            self.rhythm.begins(self.now, Haste::AtTheBeat);
            self.flips_at = Some(self.now + PERIOD);
            self.lights.show(
                &Shown {
                    surface: FILM,
                    number,
                    picture: &nits,
                    seen: Seen::WHOLE,
                    written: self.written,
                },
                ROOM,
                self.now,
            );
        }
    }

    fn goes_on_for(&mut self, lasts: Duration) -> usize {
        let before = self.drawn.len();
        let until = self.now + lasts;

        while self.now < until {
            self.turn();
            self.now += ms(1);
        }

        self.drawn.len() - before
    }

    fn is_at_rest(&mut self) -> bool {
        self.rhythm.starts(self.now).is_none()
            && self.lights.settles_at().is_none()
            && self.flips_at.is_none()
    }

    fn measured(&self) -> usize {
        self.gauge.asked.borrow().len()
    }
}

fn is_about(found: f64, wanted: f64) {
    assert!(
        (found / wanted - 1.0).abs() < 0.05,
        "{found} is not about {wanted}"
    );
}

#[test]
fn a_still_picture_is_measured_once_and_drawn_once_more_and_then_all_is_at_rest() {
    let mut screen = Screen::new(PQ);

    screen.is_given(1, 4000.0);

    assert_eq!(screen.goes_on_for(ms(20_000)), 2);
    assert_eq!(screen.measured(), 1);
    assert!(screen.is_at_rest());

    is_about(screen.drawn[0], 1000.0);
    is_about(screen.drawn[1], 4000.0);
}

#[test]
fn a_still_picture_whose_light_was_guessed_right_is_not_drawn_again() {
    let mut screen = Screen::new(PQ);

    screen.is_given(1, 1000.0);

    assert_eq!(screen.goes_on_for(ms(5000)), 1);
    assert_eq!(screen.measured(), 1);
    assert!(screen.is_at_rest());
}

#[test]
fn a_windows_game_in_scrgb_is_guessed_at_1000_nits_and_then_measured() {
    let mut screen = Screen::new(Written {
        colours: Described {
            primaries: Primaries::BT709,
            signal: Signal::Linear,
            nits: Nits {
                white: WHITE,
                ..Signal::Linear.usual_nits()
            },
            brightest: None,
            target: None,
        },
        stored: Stored::AS_USUAL,
    });

    screen.is_given(1, 4000.0);

    assert_eq!(screen.goes_on_for(ms(20_000)), 2);
    assert_eq!(screen.measured(), 1);
    assert!(screen.is_at_rest());

    is_about(screen.drawn[0], 1000.0);
    is_about(screen.drawn[1], 4000.0);
}

#[test]
fn what_is_drawn_again_for_another_reason_is_not_measured_again() {
    let mut screen = Screen::new(PQ);

    screen.is_given(1, 4000.0);
    screen.goes_on_for(ms(1000));

    for _ in 0..20 {
        screen.rhythm.has_changed();

        assert_eq!(screen.goes_on_for(ms(100)), 1);
    }

    assert_eq!(screen.measured(), 1);
}

#[test]
fn a_dimmer_still_picture_settles_with_one_frame_and_then_all_is_at_rest() {
    let mut screen = Screen::new(PQ);

    screen.is_given(1, 4000.0);
    screen.goes_on_for(ms(5000));
    screen.is_given(2, 203.0);

    assert_eq!(screen.goes_on_for(ms(900)), 1);

    is_about(screen.reached(), 4000.0);

    assert_eq!(screen.goes_on_for(ms(20_000)), 1);
    assert_eq!(screen.colours().most_light(), 1.0);
    assert_eq!(screen.measured(), 2);
    assert!(screen.is_at_rest());
}

#[test]
fn no_frame_waits_for_the_answer() {
    let mut screen = Screen::new(PQ);

    screen.gauge.is_busy.set(true);

    for number in 1..=10 {
        screen.is_given(number, 4000.0);

        assert_eq!(screen.goes_on_for(ms(40)), 1);
    }

    assert!(screen.drawn.iter().all(|nits| (nits - 1000.0).abs() < 1e-6));

    screen.gauge.is_busy.set(false);

    assert_eq!(screen.goes_on_for(ms(1000)), 1);

    is_about(screen.reached(), 4000.0);
}

#[test]
fn a_film_is_measured_once_a_picture_and_its_fall_costs_no_frames_of_its_own() {
    let mut screen = Screen::new(PQ);

    screen.is_given(1, 2000.0);
    screen.goes_on_for(ms(1000));

    let mut drawn = 0;

    for number in 2..=101 {
        screen.is_given(number, 300.0);
        drawn += screen.goes_on_for(ms(40));
    }

    assert_eq!(screen.measured(), 101);
    assert_eq!(drawn, 100);

    is_about(screen.reached(), 300.0);
}

#[test]
fn the_answer_belongs_to_the_surface_and_not_to_the_buffer() {
    let mut screen = Screen::new(PQ);

    screen.is_given(1, 4000.0);
    screen.goes_on_for(ms(100));
    screen.is_given(2, 4000.0);
    screen.goes_on_for(ms(100));

    is_about(screen.drawn[2], 4000.0);

    assert_eq!(screen.drawn.len(), 3);
    assert_eq!(screen.lights.colours_of(OTHER, PQ), PQ.colours);

    screen.lights.forget(FILM);

    assert_eq!(screen.colours(), PQ.colours);
}

#[test]
fn an_answer_that_comes_after_its_surface_is_gone_is_left_out() {
    let mut screen = Screen::new(PQ);

    screen.gauge.is_busy.set(true);
    screen.is_given(1, 4000.0);
    screen.goes_on_for(ms(50));
    screen.lights.forget(FILM);
    screen.gauge.is_busy.set(false);

    assert!(screen.lights.hear(screen.now).is_empty());
    assert_eq!(screen.colours(), PQ.colours);
}

#[test]
fn a_picture_described_otherwise_is_measured_from_the_start() {
    let otherwise = Written {
        colours: Described {
            primaries: Primaries::DISPLAY_P3,
            ..PQ.colours
        },
        ..PQ
    };
    let plain = Written {
        colours: Described::SRGB,
        ..PQ
    };
    let mut screen = Screen::new(PQ);

    screen.is_given(1, 4000.0);
    screen.goes_on_for(ms(100));
    screen.written = otherwise;

    assert_eq!(screen.colours(), otherwise.colours);

    screen.gauge.is_busy.set(true);
    screen.is_given(2, 400.0);
    screen.goes_on_for(ms(50));
    screen.written = plain;
    screen.is_given(3, 400.0);
    screen.goes_on_for(ms(50));
    screen.gauge.is_busy.set(false);
    screen.goes_on_for(ms(50));

    assert_eq!(screen.colours(), Described::SRGB);
    assert!(screen.lights.knows_nothing());

    screen.written = PQ;

    assert_eq!(screen.colours(), PQ.colours);
}

#[test]
fn what_says_its_light_or_is_not_pq_or_has_all_the_room_is_never_measured() {
    let said = Written {
        colours: Described {
            brightest: Some(600.0),
            ..PQ.colours
        },
        ..PQ
    };
    let hlg = Written {
        colours: Described {
            signal: Signal::Hlg,
            nits: Signal::Hlg.usual_nits(),
            ..PQ.colours
        },
        ..PQ
    };
    let plain = Written {
        colours: Described::SRGB,
        ..PQ
    };

    for written in [said, hlg, plain] {
        let mut screen = Screen::new(written);

        screen.is_given(1, 4000.0);

        assert_eq!(screen.goes_on_for(ms(3000)), 1);
        assert_eq!(screen.measured(), 0);
        assert_eq!(screen.colours(), written.colours);
    }

    let gauge = StandIn::default();
    let mut lights = Lights::measured_by(Some(gauge.clone()));

    lights.show(
        &Shown {
            surface: FILM,
            number: 1,
            picture: &4000.0,
            seen: Seen::WHOLE,
            written: PQ,
        },
        f64::INFINITY,
        ms(0),
    );

    assert!(gauge.asked.borrow().is_empty());
}

#[test]
fn a_card_that_cannot_measure_or_stops_to_leaves_all_as_it_was() {
    let mut without = Screen::new(PQ);

    without.lights = Lights::measured_by(None);
    without.is_given(1, 4000.0);

    assert_eq!(without.goes_on_for(ms(3000)), 1);
    assert_eq!(without.colours(), PQ.colours);

    let mut stops = Screen::new(PQ);

    stops.is_given(1, 4000.0);
    stops.goes_on_for(ms(100));
    stops.gauge.is_broken.set(true);
    stops.is_given(2, 4000.0);

    assert_eq!(stops.goes_on_for(ms(3000)), 1);
    assert_eq!(stops.colours(), PQ.colours);
    assert!(stops.is_at_rest());
}

#[test]
#[ignore = "needs a Vulkan driver"]
fn a_picture_past_1000_nits_is_drawn_by_its_own_light_after_the_first_frame() {
    const SIZE: Size = Size {
        width: 64,
        height: 32,
    };

    let renderer = Renderer::open_to_draw().unwrap();
    let mut canvas = renderer
        .canvas_to_read(Onto::plain(SIZE), &Display::SRGB)
        .unwrap();
    let mut lights: Lights<Meter> = Lights::measured_by(Some(renderer.meter().unwrap()));
    let picture = renderer.picture_in(SIZE, Depth::Ten, false).unwrap();
    let pixels: Vec<u8> = (0..SIZE.width * SIZE.height)
        .flat_map(|at| {
            let nits = if at % SIZE.width < 32 { 1000.0 } else { 4000.0 };
            let code = (signal_of(nits) * 1023.0).round() as u32;

            (code << 20 | code << 10 | code).to_le_bytes()
        })
        .collect();

    picture
        .fill(SIZE.width as u32 * 4, |bytes| {
            bytes.copy_from_slice(&pixels);
            Ok(())
        })
        .unwrap();

    let mut drawn = |picture: &Picture, colours| {
        let mut scene = Scene::default();

        scene.image(Image {
            area: Rect::new(0, 0, SIZE.width, SIZE.height),
            seen: Seen::WHOLE,
            picture: picture.clone(),
            opacity: 1.0,
            colours,
            stored: Stored::AS_USUAL,
            is_opaque: false,
        });
        canvas.draw_to_read(&scene).unwrap();

        let bytes = canvas.read().unwrap().unwrap();

        [16, 48].map(|x| bytes[(16 * SIZE.width as usize + x) * 4 + 1])
    };
    let shown = Shown {
        surface: FILM,
        number: 1,
        picture: &picture,
        seen: Seen::WHOLE,
        written: PQ,
    };

    assert_eq!(drawn(&picture, lights.colours_of(FILM, PQ)), [255; 2]);

    lights.show(&shown, ROOM, ms(0));

    let mut turns = Vec::new();

    while turns.is_empty() {
        turns = lights.hear(ms(1));
        std::thread::yield_now();
    }

    assert_eq!(turns.len(), 1);
    assert!(looks_otherwise(turns[0].before, turns[0].after, ROOM));

    let [dimmer, brighter] = drawn(&picture, lights.colours_of(FILM, PQ));

    assert!(dimmer + 2 < brighter, "{dimmer} {brighter}");

    lights.show(&shown, ROOM, ms(20));

    assert_eq!(lights.measuring().count(), 0);
    assert!(lights.hear(ms(5000)).is_empty());
}
