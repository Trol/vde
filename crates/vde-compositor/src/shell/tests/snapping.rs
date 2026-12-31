use vde_core::{Edge, Rect};
use wayland_client::protocol::{wl_compositor::WlCompositor, wl_region::WlRegion};
use wayland_protocols::xdg::shell::client::xdg_toplevel::State;

use super::{Desk, LEFT, Pane, Program, screen};
use crate::shell::{Look, Piece, Shape};

const SUPER: u16 = 125;
const RIGHT: u16 = 0x111;
const LEFT_HALF: Rect = Rect::new(0, 0, 500, 800);

impl Desk {
    fn landing(&self) -> Option<Rect> {
        self.shell.landing.as_ref().map(|landing| landing.area)
    }
}

impl Program {
    fn follows(&mut self, desk: &mut Desk, pane: &Pane) -> (i32, i32, Vec<State>) {
        desk.talk(self);

        let told = self.heard.configured.last().unwrap().clone();

        self.show(pane, told.0, told.1);
        desk.talk(self);
        told
    }
}

#[test]
fn a_window_dragged_to_an_edge_takes_half_the_screen_and_is_itself_again_once_pulled_off() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 200, 100);
    let before = desk.areas()[0];

    desk.point_at(before.origin.x + 100, before.origin.y + 10);
    desk.press(LEFT);
    pane.toplevel._move(&program.global(), 0);
    desk.talk(&mut program);
    desk.point_at(300, 300);

    assert_eq!(desk.landing(), None);

    desk.point_at(2, 400);

    assert_eq!(desk.landing(), Some(LEFT_HALF));

    desk.release(LEFT);

    assert_eq!(desk.landing(), None);

    let (width, height, states) = program.follows(&mut desk, &pane);

    assert_eq!((width, height), (500, 800));
    assert!(states.contains(&State::TiledLeft) && states.contains(&State::TiledBottom));
    assert!(!states.contains(&State::TiledRight));
    assert_eq!(desk.areas(), [LEFT_HALF]);

    desk.point_at(250, 10);
    desk.press(LEFT);
    pane.toplevel._move(&program.global(), 0);
    desk.talk(&mut program);
    desk.point_at(254, 12);

    assert_eq!(desk.areas(), [LEFT_HALF]);

    desk.point_at(600, 300);

    let (width, height, _) = program.follows(&mut desk, &pane);

    assert_eq!((width, height), (200, 100));
    assert_eq!(desk.areas(), [Rect::new(500, 290, 200, 100)]);
}

#[test]
fn a_window_on_half_of_the_screen_keeps_its_corners_its_line_and_its_shadow() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 500, 800);
    let whole: WlRegion = program
        .global::<WlCompositor>()
        .create_region(&program.handle, ());

    whole.add(0, 0, 500, 800);
    pane.surface.set_opaque_region(Some(&whole));
    desk.shell.step_the_focused(Edge::Left);
    program.follows(&mut desk, &pane);

    let frame: Vec<(Piece, bool)> = desk
        .shell
        .placed()
        .iter()
        .map(|placed| {
            let round = placed.round.unwrap();

            (placed.piece, round.corner > 0.0 && round.area == LEFT_HALF)
        })
        .collect();

    assert_eq!(
        frame,
        [Piece::Shadow, Piece::Picture, Piece::Line].map(|piece| (piece, true))
    );
}

#[test]
fn a_window_that_cannot_be_that_large_does_not_land() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 200, 100);
    let before = desk.areas();

    pane.toplevel.set_max_size(300, 300);
    desk.talk(&mut program);
    desk.shell.step_the_focused(Edge::Left);

    assert_eq!(desk.areas(), before);
}

#[test]
fn the_focused_window_steps_over_to_the_screen_beside() {
    let mut desk = Desk::new();

    desk.shell
        .show_on(vec![screen("DP-1", 1.0), screen("DP-2", 1.0)]);

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 200, 100);

    desk.shell.step_the_focused(Edge::Right);
    program.follows(&mut desk, &pane);

    assert_eq!(desk.areas(), [Rect::new(500, 0, 500, 800)]);

    desk.shell.step_the_focused(Edge::Right);
    program.follows(&mut desk, &pane);

    assert_eq!(desk.areas(), [Rect::new(1000, 0, 500, 800)]);

    desk.shell.send_the_focused(Edge::Left);

    assert_eq!(desk.areas(), [LEFT_HALF]);

    desk.shell.send_the_focused(Edge::Left);

    assert_eq!(desk.areas(), [LEFT_HALF]);
}

#[test]
fn a_window_is_moved_and_resized_anywhere_on_it_while_super_is_held() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 200, 100);
    let Rect { origin, .. } = desk.areas()[0];

    desk.key(SUPER, true, 1);
    desk.point_at(origin.x + 150, origin.y + 80);
    desk.press(LEFT);
    desk.point_at(origin.x + 170, origin.y + 90);
    desk.release(LEFT);

    assert_eq!(
        desk.areas(),
        [Rect::new(origin.x + 20, origin.y + 10, 200, 100)]
    );

    desk.press(RIGHT);
    desk.point_at(origin.x + 200, origin.y + 130);

    let (width, height, _) = program.follows(&mut desk, &pane);

    assert_eq!((width, height), (230, 140));

    desk.release(RIGHT);
    desk.key(SUPER, false, 1);

    assert_eq!(desk.areas()[0].origin.x, origin.x + 20);
}

#[test]
fn with_super_the_nearest_corner_of_a_window_follows_wherever_it_is_held() {
    for (held, size) in [
        ((280, 160), (340, 340)),
        ((20, 160), (260, 340)),
        ((160, 20), (340, 260)),
        ((140, 140), (260, 260)),
    ] {
        let mut desk = Desk::new();

        let mut program = desk.enter();

        let pane = program.opened(&mut desk, 300, 300);
        let Rect { origin, .. } = desk.areas()[0];

        desk.key(SUPER, true, 1);
        desk.point_at(origin.x + held.0, origin.y + held.1);
        desk.press(RIGHT);
        desk.point_at(origin.x + held.0 + 40, origin.y + held.1 + 40);

        let (width, height, _) = program.follows(&mut desk, &pane);

        let is_so = width.abs_diff(size.0) <= 1 && height.abs_diff(size.1) <= 1;

        assert!(is_so, "{width} × {height} when held at {held:?}");
    }
}

#[test]
fn with_super_a_maximized_window_is_made_smaller_from_where_it_lies() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 300, 300);

    pane.toplevel.set_maximized();
    program.follows(&mut desk, &pane);
    desk.key(SUPER, true, 1);
    desk.point_at(700, 600);
    desk.press(RIGHT);
    desk.point_at(600, 500);

    let (width, height, states) = program.follows(&mut desk, &pane);

    assert_eq!((width, height), (900, 700));
    assert!(!states.contains(&State::Maximized));
    assert_eq!(desk.areas(), [Rect::new(0, 0, 900, 700)]);
}

#[test]
fn with_super_two_windows_side_by_side_share_the_room_wherever_one_is_held() {
    for at in [100, 400] {
        let mut desk = Desk::new();

        let [(mut left, one), _right] = side_by_side(&mut desk);

        desk.key(SUPER, true, 1);
        desk.point_at(at, 300);
        desk.press(RIGHT);
        desk.point_at(at + 100, 300);

        let (width, height, states) = left.follows(&mut desk, &one);

        assert_eq!((width, height), (600, 800));
        assert!(states.contains(&State::TiledLeft));
    }
}

fn side_by_side(desk: &mut Desk) -> [(Program, Pane); 2] {
    [Edge::Left, Edge::Right].map(|edge| {
        let mut program = desk.enter();

        let pane = program.opened(desk, 200, 100);

        desk.shell.step_the_focused(edge);
        program.follows(desk, &pane);
        (program, pane)
    })
}

#[test]
fn two_windows_side_by_side_are_made_wider_and_narrower_together_by_the_line_between_them() {
    let mut desk = Desk::new();

    let [(mut left, one), (mut right, other)] = side_by_side(&mut desk);

    desk.point_at(501, 300);

    assert_eq!(desk.shell.seat.look, Look::Shape(Shape::ColResize));

    desk.press(LEFT);
    desk.point_at(601, 300);

    let (width, height, states) = left.follows(&mut desk, &one);

    assert_eq!((width, height), (600, 800));
    assert!(states.contains(&State::Resizing) && states.contains(&State::TiledLeft));
    assert_eq!(
        desk.areas(),
        [Rect::new(0, 0, 600, 800), Rect::new(500, 0, 500, 800)]
    );

    let (width, _, states) = right.follows(&mut desk, &other);

    assert_eq!(width, 400);
    assert!(states.contains(&State::Resizing));
    assert_eq!(
        desk.areas(),
        [Rect::new(0, 0, 600, 800), Rect::new(600, 0, 400, 800)]
    );

    desk.release(LEFT);

    for (program, pane) in [(&mut left, &one), (&mut right, &other)] {
        assert!(
            !program
                .follows(&mut desk, pane)
                .2
                .contains(&State::Resizing)
        );
    }

    desk.press(LEFT);
    desk.release(LEFT);
    desk.press(LEFT);
    desk.release(LEFT);

    assert_eq!(left.follows(&mut desk, &one).0, 500);
    assert_eq!(right.follows(&mut desk, &other).0, 500);
}

#[test]
fn the_line_stops_where_a_window_would_be_too_small_and_the_next_takes_what_is_left() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 200, 100);

    pane.toplevel.set_min_size(300, 50);
    pane.surface.commit();
    desk.talk(&mut program);
    desk.shell.step_the_focused(Edge::Left);
    program.follows(&mut desk, &pane);
    desk.point_at(480, 300);

    assert_ne!(desk.shell.seat.look, Look::Shape(Shape::ColResize));

    desk.key(SUPER, true, 1);
    desk.press(RIGHT);
    desk.point_at(100, 300);
    desk.release(RIGHT);
    desk.key(SUPER, false, 1);

    assert_eq!(program.follows(&mut desk, &pane).0, 300);

    let mut other = desk.enter();

    let beside = other.opened(&mut desk, 200, 100);

    desk.shell.step_the_focused(Edge::Right);
    other.follows(&mut desk, &beside);

    assert_eq!(
        desk.areas(),
        [Rect::new(0, 0, 300, 800), Rect::new(300, 0, 700, 800)]
    );

    drop((program, other));

    let mut anew = desk.enter();

    let pane = anew.opened(&mut desk, 200, 100);

    desk.shell.step_the_focused(Edge::Left);
    anew.follows(&mut desk, &pane);

    assert_eq!(desk.areas(), [LEFT_HALF]);
}

#[test]
fn a_window_that_lies_over_the_line_is_pressed_and_not_the_line() {
    let mut desk = Desk::new();

    let _both = side_by_side(&mut desk);
    let mut program = desk.enter();

    let _pane = program.opened(&mut desk, 200, 100);

    desk.point_at(501, 400);

    assert_ne!(desk.shell.seat.look, Look::Shape(Shape::ColResize));

    desk.point_at(501, 100);

    assert_eq!(desk.shell.seat.look, Look::Shape(Shape::ColResize));
}
