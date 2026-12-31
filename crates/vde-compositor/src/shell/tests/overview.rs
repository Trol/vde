use std::time::Duration;

use vde_core::Rect;
use vde_input::{Gesture, Input};

use super::{Desk, LEFT};
use crate::shell::{Fill, Laid, Subject};

const ESCAPE: u16 = 1;
const LEFT_ARROW: u16 = 105;
const ENTER: u16 = 28;
const OPENED: Duration = Duration::from_secs(1);

impl Desk {
    pub fn pictures(&self) -> Vec<Rect> {
        self.shell
            .laid(Subject::AllAsItMoves)
            .into_iter()
            .filter_map(|laid| match laid {
                Laid::Picture(placed) => Some(placed.area),
                Laid::Plate(_) => None,
            })
            .collect()
    }

    pub fn plates(&self, wanted: impl Fn(Fill) -> bool) -> Vec<Rect> {
        self.shell
            .laid(Subject::AllAsItMoves)
            .into_iter()
            .filter_map(|laid| match laid {
                Laid::Plate(plate) if wanted(plate.fill) => Some(plate.area),
                _ => None,
            })
            .collect()
    }

    fn strike(&mut self, code: u16) {
        for is_pressed in [true, false] {
            self.hear(Input::Key { code, is_pressed });
        }
    }

    fn click_on(&mut self, area: Rect) {
        self.point_at(
            area.origin.x + area.size.width / 2,
            area.origin.y + area.size.height / 2,
        );
        self.press(LEFT);
        self.release(LEFT);
    }

    pub fn focused(&self) -> String {
        let focused = self.shell.desktop.focused().unwrap().id;

        self.shell.toplevels[&focused].title.clone()
    }
}

#[test]
fn all_windows_are_seen_beside_one_another_and_one_is_taken_by_a_click() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    for name in ["First", "Second"] {
        program
            .opened(&mut desk, 700, 600)
            .toplevel
            .set_title(name.to_owned());
        desk.talk(&mut program);
    }

    let lie = desk.areas();

    assert!(lie[0].meets(&lie[1]));
    assert_eq!(desk.focused(), "Second");

    desk.shell.show_all_windows_or_not();
    desk.shell.time_is(OPENED);

    let seen = desk.pictures();

    assert_eq!(seen.len(), 2);
    assert!(!seen[0].meets(&seen[1]));
    assert!(seen.iter().all(|area| area.size.width < 500));
    assert_eq!(desk.areas(), lie);

    desk.click_on(seen[0]);

    assert_eq!(desk.focused(), "First");

    desk.shell.time_is(OPENED * 2);

    assert_eq!(desk.pictures(), desk.areas());
}

#[test]
fn many_desks_on_a_narrow_screen_do_not_panic_from_above() {
    let mut desk = Desk::new();
    let mut narrow = super::screen("DP-1", 1.0);

    narrow.size = vde_core::Size {
        width: 80,
        height: 80,
    };
    desk.shell.show_on(vec![narrow]);
    desk.shell.has_desks(9, false);
    desk.shell.show_all_windows_or_not();
    desk.shell.time_is(OPENED);

    assert!(!desk.shell.laid(Subject::AllAsItMoves).is_empty());
}

#[test]
fn what_moves_is_drawn_until_it_is_there() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    program.opened(&mut desk, 980, 780);
    desk.shell.was_stale(Duration::ZERO);
    desk.shell.show_all_windows_or_not();

    let from = desk.pictures()[0];
    let stale = |desk: &mut Desk, at: Duration| {
        desk.shell.time_is(at);
        desk.shell.was_stale(at).is_on("DP-1")
    };

    assert_eq!(from, desk.areas()[0]);
    assert!(stale(&mut desk, Duration::from_millis(60)));

    let half_way = desk.pictures()[0];

    assert!(half_way.size.width < from.size.width);
    assert!(stale(&mut desk, OPENED));
    assert!(desk.pictures()[0].size.width < half_way.size.width);
    assert!(!stale(&mut desk, OPENED * 2));
}

#[test]
fn the_view_of_all_windows_goes_back_from_where_it_is_when_it_is_left_half_way() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    program.opened(&mut desk, 980, 780);
    desk.shell.was_stale(Duration::ZERO);
    desk.shell.show_all_windows_or_not();

    let small_after = |desk: &mut Desk, millis: u64| {
        let at = Duration::from_millis(millis);

        desk.shell.time_is(at);
        desk.shell.was_stale(at);
        desk.pictures()[0].size.width
    };
    let half_way = small_after(&mut desk, 100);

    desk.shell.show_all_windows_or_not();

    assert_eq!(small_after(&mut desk, 100), half_way);

    let on_its_way_back = small_after(&mut desk, 108);

    assert!(
        (half_way - 10..half_way + 60).contains(&on_its_way_back),
        "{half_way} {on_its_way_back}"
    );

    desk.shell.show_all_windows_or_not();

    assert_eq!(small_after(&mut desk, 108), on_its_way_back);
    assert!(small_after(&mut desk, 400) < half_way);
}

#[test]
fn keys_choose_a_window_or_leave_everything_as_it_was() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    for name in ["First", "Second"] {
        program.named(&mut desk, name);
    }

    desk.shell.show_all_windows_or_not();
    desk.strike(ESCAPE);
    desk.shell.time_is(OPENED);

    assert_eq!(desk.focused(), "Second");

    desk.shell.show_all_windows_or_not();
    desk.strike(LEFT_ARROW);
    desk.strike(LEFT_ARROW);
    desk.strike(ENTER);

    assert_eq!(desk.focused(), "First");
}

#[test]
fn a_window_is_carried_to_another_desktop() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    desk.shell.has_desks(2, false);
    program.opened(&mut desk, 300, 200);
    desk.shell.show_all_windows_or_not();
    desk.shell.time_is(OPENED);

    let plates = desk.plates(|fill| fill == Fill::Desk);
    let window = *desk.pictures().last().unwrap();

    desk.point_at(window.origin.x + 20, window.origin.y + 20);
    desk.press(LEFT);
    desk.point_at(plates[1].origin.x + 30, plates[1].origin.y + 20);
    desk.release(LEFT);

    assert!(desk.areas().is_empty());

    desk.click_on(plates[1]);
    desk.shell.leave_the_overview();

    assert_eq!(desk.areas().len(), 1);
}

#[test]
fn four_fingers_up_show_all_windows_and_down_go_back() {
    let mut desk = Desk::new();
    let swipe = |desk: &mut Desk, down: f64| {
        for gesture in [
            Gesture::SwipeBegins { fingers: 4 },
            Gesture::Swiped { right: 0.0, down },
            Gesture::SwipeEnds {
                is_cancelled: false,
            },
        ] {
            desk.hear(Input::Gesture(gesture));
        }
    };

    swipe(&mut desk, -200.0);

    assert!(desk.shell.is_seen_from_above());

    swipe(&mut desk, 200.0);

    assert!(!desk.shell.is_seen_from_above());
}

#[test]
fn windows_put_away_are_seen_from_above_and_one_of_them_is_brought_back_by_a_click() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    for name in ["First", "Second"] {
        program.named(&mut desk, name);
    }

    desk.shell.minimize_the_focused();

    assert_eq!(desk.focused(), "First");
    assert_eq!(desk.areas().len(), 1);

    desk.shell.show_all_windows_or_not();
    desk.shell.time_is(OPENED);

    let titles = desk.plates(|fill| matches!(fill, Fill::Title(_)));

    assert_eq!(titles.len(), 2);

    desk.click_on(titles[1]);
    desk.shell.time_is(OPENED * 2);

    assert_eq!(desk.focused(), "Second");
    assert_eq!(desk.areas().len(), 2);
}

#[test]
fn the_window_pointed_at_is_asked_to_close_by_the_cross_on_its_corner() {
    let mut desk = Desk::new();
    let cross = |fill| matches!(fill, Fill::Close { .. });

    let mut program = desk.enter();

    program.opened(&mut desk, 300, 200);
    desk.shell.show_all_windows_or_not();
    desk.shell.time_is(OPENED);

    let window = desk.pictures()[0];

    desk.point_at(5, 700);
    desk.point_at(window.origin.x + 40, window.origin.y + 40);

    let crosses = desk.plates(cross);

    assert_eq!(crosses.len(), 1);

    desk.click_on(crosses[0]);
    desk.talk(&mut program);

    assert_eq!(program.heard.closed, 1);
    assert!(desk.shell.is_seen_from_above());
}

#[test]
fn those_that_stay_glide_together_when_a_window_goes() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    program.opened(&mut desk, 700, 600);

    let gone = program.opened(&mut desk, 700, 600);

    desk.shell.show_all_windows_or_not();
    desk.shell.time_is(OPENED);

    let before = desk.pictures()[0];

    gone.toplevel.destroy();
    gone.shell.destroy();
    gone.surface.destroy();
    desk.talk(&mut program);
    desk.shell.time_is(OPENED);

    assert_eq!(desk.pictures(), [before]);

    desk.shell.time_is(OPENED + Duration::from_millis(60));

    let on_the_way = desk.pictures()[0];

    desk.shell.time_is(OPENED * 2);

    let there = desk.pictures()[0];

    assert!(before.size.width < on_the_way.size.width);
    assert!(on_the_way.size.width < there.size.width);
}
