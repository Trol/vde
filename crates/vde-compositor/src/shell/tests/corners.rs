use std::time::Duration;

use vde_config::{Corners, InACorner};

use super::{Desk, LEFT};

const TOP_LEFT: (i32, i32) = (0, 0);
const THE_MIDDLE: (i32, i32) = (400, 300);

const fn ms(count: u64) -> Duration {
    Duration::from_millis(count)
}

fn desk() -> Desk {
    let mut desk = Desk::new();

    desk.shell.has_corners_that_do(Corners {
        top_left: InACorner::AllWindows,
        ..Corners::default()
    });
    desk
}

fn goes_to(desk: &mut Desk, (x, y): (i32, i32), at: u64) {
    desk.shell.time_is(ms(at));
    desk.point_at(x, y);
}

#[test]
fn a_corner_acts_once_the_pointer_rested_in_it_and_again_only_after_it_left() {
    let mut desk = desk();

    let mut program = desk.enter();

    let _pane = program.opened(&mut desk, 300, 200);

    goes_to(&mut desk, THE_MIDDLE, 0);
    goes_to(&mut desk, TOP_LEFT, 1000);

    assert_eq!(desk.shell.does_what_the_corner_does_at(), Some(ms(1150)));

    desk.shell.time_is(ms(1149));

    assert!(!desk.shell.is_seen_from_above());

    desk.shell.time_is(ms(1150));

    assert!(desk.shell.is_seen_from_above());

    goes_to(&mut desk, (4, 4), 1200);
    goes_to(&mut desk, TOP_LEFT, 1300);
    desk.shell.time_is(ms(3000));

    assert!(desk.shell.is_seen_from_above());

    goes_to(&mut desk, THE_MIDDLE, 3100);
    goes_to(&mut desk, TOP_LEFT, 3200);
    desk.shell.time_is(ms(3350));

    assert!(!desk.shell.is_seen_from_above());
}

#[test]
fn a_corner_only_brushed_or_reached_with_a_button_held_does_nothing() {
    let mut desk = desk();

    let mut program = desk.enter();

    let _pane = program.opened(&mut desk, 300, 200);

    goes_to(&mut desk, TOP_LEFT, 0);
    goes_to(&mut desk, THE_MIDDLE, 100);
    desk.shell.time_is(ms(1000));

    assert!(!desk.shell.is_seen_from_above());

    desk.press(LEFT);
    goes_to(&mut desk, TOP_LEFT, 2000);
    desk.shell.time_is(ms(3000));

    assert!(!desk.shell.is_seen_from_above());
}

#[test]
fn corners_do_nothing_unless_they_are_told_to() {
    let mut desk = Desk::new();

    goes_to(&mut desk, TOP_LEFT, 0);

    assert_eq!(desk.shell.does_what_the_corner_does_at(), None);
}
