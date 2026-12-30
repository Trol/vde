use std::time::Duration;

use vde_config::Motion;
use vde_core::Rect;

use super::{Desk, Stale, locking::Locker};
use crate::shell::Laid;

const HALF_WAY: Duration = Duration::from_millis(50);
const AT_REST: Duration = Duration::from_secs(2);

impl Desk {
    fn moving() -> Self {
        let mut desk = Self::new();

        desk.shell.moves_as(Motion::default());
        desk.at(Duration::ZERO);
        desk
    }

    fn at(&mut self, now: Duration) -> Stale {
        self.shell.time_is(now);
        self.shell.was_stale(now)
    }

    fn opacities(&self) -> Vec<f32> {
        self.shell
            .laid(None)
            .into_iter()
            .filter_map(|laid| match laid {
                Laid::Picture(placed) => Some(placed.opacity),
                Laid::Plate(_) => None,
            })
            .collect()
    }
}

#[test]
fn a_window_grows_as_it_opens_and_is_clicked_where_it_will_be() {
    let mut desk = Desk::moving();

    let mut program = desk.enter();

    program.opened(&mut desk, 400, 300);
    desk.at(Duration::ZERO);

    let area = desk.areas()[0];

    assert!(desk.at(HALF_WAY).is_on("DP-1"));
    assert!(desk.pictures()[0].size.width < area.size.width);
    assert!(desk.opacities()[0] < 1.0);
    assert_eq!(desk.areas(), [area]);

    assert!(desk.at(AT_REST).is_on("DP-1"));
    assert_eq!(desk.pictures(), [area]);
    assert_eq!(desk.opacities(), [1.0]);
    assert_eq!(desk.at(AT_REST * 2), Stale::Nowhere);
}

#[test]
fn what_closes_is_seen_and_its_picture_kept_until_it_is_gone() {
    let mut desk = Desk::moving();

    let mut program = desk.enter();

    program.opened(&mut desk, 400, 300);
    desk.at(Duration::ZERO);
    desk.at(AT_REST);
    drop(program);

    let mut other = desk.enter();

    desk.talk(&mut other);

    assert_eq!(desk.areas(), []);
    assert_eq!(desk.shell.forgotten(), []);

    desk.at(AT_REST);
    desk.at(AT_REST + HALF_WAY);

    assert_eq!(desk.pictures().len(), 1);
    assert_eq!(desk.shell.forgotten(), []);

    desk.at(AT_REST * 2);

    assert_eq!(desk.pictures(), []);
    assert_eq!(desk.shell.forgotten().len(), 1);
}

#[test]
fn a_window_glides_to_the_size_it_is_given() {
    let mut desk = Desk::moving();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 400, 300);

    desk.at(Duration::ZERO);
    desk.at(AT_REST);

    let before = desk.areas()[0];

    pane.toplevel.set_maximized();
    desk.talk(&mut program);
    program.show(&pane, 1000, 800);
    desk.talk(&mut program);
    desk.at(AT_REST);
    desk.at(AT_REST + HALF_WAY);

    let half_way = desk.pictures()[0].size.width;

    assert!(before.size.width < half_way && half_way < 1000);

    desk.at(AT_REST * 2);

    assert_eq!(desk.pictures(), [Rect::new(0, 0, 1000, 800)]);
}

#[test]
fn a_locked_screen_shows_nothing_that_was_still_leaving() {
    let mut desk = Desk::moving();

    let mut program = desk.enter();
    let _locker = Locker::enters(&mut desk);

    program.opened(&mut desk, 400, 300);
    desk.at(Duration::ZERO);
    desk.at(HALF_WAY);
    desk.shell.ask_to_lock();
    desk.at(HALF_WAY);

    assert_eq!(desk.pictures(), []);
}

#[test]
fn nothing_moves_once_it_is_off() {
    let mut desk = Desk::new();

    desk.shell.moves_as(Motion {
        is_on: false,
        ..Motion::default()
    });

    let mut program = desk.enter();

    program.opened(&mut desk, 400, 300);
    desk.at(Duration::ZERO);

    assert_eq!(desk.pictures(), desk.areas());
    assert_eq!(desk.opacities(), [1.0]);
}
