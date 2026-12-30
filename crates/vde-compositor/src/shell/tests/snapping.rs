use vde_core::{Edge, Rect};
use wayland_protocols::xdg::shell::client::xdg_toplevel::State;

use super::{Desk, LEFT, Pane, Program, screen};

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
