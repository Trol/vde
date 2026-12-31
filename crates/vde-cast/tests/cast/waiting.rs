use std::time::{Duration, Instant};

use vde_stream::{
    Colours, Pixel,
    stand_ins::{Consumer, Daemon, Wanted},
};

use crate::{Film, What, compositor::Compositor, joins, until, waits};

const SRGB: Wanted = Wanted {
    pixel: Pixel::Bgrx,
    colours: Some(Colours::SRGB),
    takes_it_from_the_gpu: false,
};
const GROUP: &str = "filmed";
const WELL_WITHIN_PATIENCE: Duration = Duration::from_millis(150);
const A_WHILE: Duration = Duration::from_millis(500);
const MANY: usize = 25;

#[derive(Clone, Copy, Debug)]
enum Driver {
    Ours,
    Another,
}

struct Shared {
    film: Film,
    _compositor: Compositor,
    daemon: Daemon,
    driver: Driver,
}

impl Shared {
    fn of(driver: Driver, changes: bool) -> Self {
        let daemon = match driver {
            Driver::Ours => Daemon::started(),
            Driver::Another => Daemon::driving(GROUP),
        };
        let compositor = Compositor::started(daemon.folder(), changes);

        let film = Film::of(&daemon, &compositor, What::Screen);

        Self {
            film,
            _compositor: compositor,
            daemon,
            driver,
        }
    }

    fn viewer(&self) -> Consumer {
        let mut viewer = match self.driver {
            Driver::Ours => Consumer::looking(&self.daemon, SRGB),
            Driver::Another => Consumer::grouped(&self.daemon, SRGB, GROUP),
        };

        joins(&mut viewer, self.film.node);
        viewer
    }
}

fn newest_in_front_of(viewer: &Consumer) -> Option<u64> {
    viewer
        .holds()
        .into_iter()
        .map(|at| viewer.number_of(at))
        .max()
}

fn finishes(viewer: &mut Consumer) -> Option<u64> {
    let found = viewer.handed();

    found.into_iter().map(|at| viewer.number_of(at)).max()
}

fn received_over(viewer: &mut Consumer, time: Duration) -> usize {
    let asked = Instant::now();
    let mut newest = viewer.handed_over();
    let mut received = 0;

    while asked.elapsed() < time {
        waits(viewer);
        viewer.look();

        if let Some(number) = finishes(viewer)
            && number > newest
        {
            newest = number;
            received += 1;
        }
    }

    received
}

fn looks_on(viewer: &mut Consumer, time: Duration) {
    let asked = Instant::now();

    while asked.elapsed() < time {
        waits(viewer);
        viewer.look();
    }
}

fn is_given_one_and_does_not_finish(viewer: &mut Consumer) -> u64 {
    let before = viewer.handed_over();
    let mut given = None;

    until(viewer, "a picture to be given", |viewer| {
        given = newest_in_front_of(viewer).filter(|number| *number > before);
        given.is_some()
    });
    given.unwrap()
}

fn joined_and_quick(shared: &Shared) -> Consumer {
    let mut viewer = shared.viewer();

    until(&mut viewer, "the first pictures", |viewer| {
        finishes(viewer).is_some_and(|number| number > 5)
    });
    viewer
}

fn nothing_more_is_handed_over_until_who_looks_has_finished(driver: Driver) {
    let shared = Shared::of(driver, true);
    let mut viewer = joined_and_quick(&shared);

    let given = is_given_one_and_does_not_finish(&mut viewer);

    looks_on(&mut viewer, WELL_WITHIN_PATIENCE);

    let more = viewer.handed_over() - given;

    assert_eq!(
        more, 0,
        "{more} more were handed over before the last was finished with"
    );

    let asked = Instant::now();

    until(&mut viewer, "the next", |viewer| {
        finishes(viewer).is_some_and(|number| number > given)
    });

    assert!(
        asked.elapsed() < WELL_WITHIN_PATIENCE,
        "{:?}",
        asked.elapsed()
    );
}

fn a_quick_viewer_receives(driver: Driver, at_least: usize) {
    let shared = Shared::of(driver, true);
    let mut viewer = joined_and_quick(&shared);

    let received = received_over(&mut viewer, A_WHILE);

    println!("{driver:?}: {received} in {A_WHILE:?}");

    assert!(received >= at_least, "only {received} in {A_WHILE:?}");
}

#[test]
#[ignore = "needs a PipeWire daemon and a Vulkan driver"]
fn a_slow_viewer_is_handed_nothing_more_until_it_has_finished() {
    nothing_more_is_handed_over_until_who_looks_has_finished(Driver::Ours);
}

#[test]
#[ignore = "needs a PipeWire daemon and a Vulkan driver"]
fn a_slow_viewer_is_waited_for_where_another_drives() {
    nothing_more_is_handed_over_until_who_looks_has_finished(Driver::Another);
}

#[test]
#[ignore = "needs a PipeWire daemon and a Vulkan driver"]
fn a_quick_viewer_receives_every_picture_there_is_time_for() {
    a_quick_viewer_receives(Driver::Ours, MANY);
}

#[test]
#[ignore = "needs a PipeWire daemon and a Vulkan driver"]
fn a_quick_viewer_receives_one_each_time_round_where_another_drives() {
    a_quick_viewer_receives(Driver::Another, 12);
}

#[test]
#[ignore = "needs a PipeWire daemon and a Vulkan driver"]
fn a_viewer_that_hangs_does_not_stop_the_film() {
    for driver in [Driver::Ours, Driver::Another] {
        let shared = Shared::of(driver, true);
        let mut viewer = joined_and_quick(&shared);

        let given = is_given_one_and_does_not_finish(&mut viewer);

        looks_on(&mut viewer, Duration::from_millis(900));

        let more = viewer.handed_over() - given;

        assert!((2..=5).contains(&more), "{driver:?}: {more} more in 900 ms");
    }
}

#[test]
#[ignore = "needs a PipeWire daemon and a Vulkan driver"]
fn who_comes_after_one_that_hung_and_left_receives_as_if_it_had_never_been() {
    let shared = Shared::of(Driver::Ours, true);
    let mut hung = joined_and_quick(&shared);

    is_given_one_and_does_not_finish(&mut hung);
    drop(hung);

    let mut viewer = joined_and_quick(&shared);

    let received = received_over(&mut viewer, A_WHILE);

    assert!(received >= MANY, "only {received} in {A_WHILE:?}");
}

#[test]
#[ignore = "needs a PipeWire daemon and a Vulkan driver"]
fn who_joins_while_another_hangs_gets_the_picture_of_a_still_screen() {
    let shared = Shared::of(Driver::Ours, false);
    let mut hung = shared.viewer();

    until(&mut hung, "the only picture", |viewer| {
        newest_in_front_of(viewer).is_some()
    });

    let mut viewer = shared.viewer();
    let asked = Instant::now();

    until(&mut viewer, "that picture", |viewer| {
        hung.look();
        finishes(viewer).is_some()
    });

    assert!(asked.elapsed() < A_WHILE * 2, "{:?}", asked.elapsed());
}
