use std::time::Duration;

use vde_core::Rect;
use vde_input::{Input, Touch};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_protocols::xdg::shell::client::xdg_toplevel::State;

use super::{Desk, LEFT, parts, screen};
use crate::shell::{Guest, Shown};

const FIRST: Rect = Rect::new(0, 0, 1000, 800);
const SECOND: Rect = Rect::new(1000, 0, 1000, 800);

fn with_two() -> Desk {
    let mut desk = Desk::new();

    desk.shell
        .show_on(vec![screen("DP-1", 1.0), screen("DP-2", 1.0)]);
    desk
}

fn point_at_the_second(desk: &mut Desk) {
    desk.point_at(500, 400);
    desk.shell.hear(Input::moved(1000.0, 0.0), Duration::ZERO);
}

#[test]
fn a_window_opens_where_the_pointer_is_and_fills_that_screen() {
    let mut desk = with_two();

    let mut program = desk.enter();

    point_at_the_second(&mut desk);

    let pane = program.opened(&mut desk, 200, 100);

    assert_eq!(desk.areas(), [Rect::new(1400, 350, 200, 100)]);

    pane.toplevel.set_maximized();
    desk.talk(&mut program);

    assert_eq!(desk.areas()[0].origin, SECOND.origin);
}

#[test]
fn a_window_that_filled_the_screen_goes_back_to_what_it_was() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 200, 100);
    let mut states = |ask: &dyn Fn()| {
        ask();
        desk.talk(&mut program);
        program.heard.configured.last().unwrap().2.clone()
    };

    states(&|| pane.toplevel.set_maximized());

    assert!(states(&|| pane.toplevel.set_fullscreen(None)).contains(&State::Fullscreen));
    assert!(states(&|| pane.toplevel.unset_fullscreen()).contains(&State::Maximized));
    assert!(!states(&|| pane.toplevel.unset_maximized()).contains(&State::Maximized));
}

#[test]
fn a_program_chooses_the_screen_it_fills() {
    let mut desk = with_two();

    let mut program = desk.enter();

    let screens: [WlOutput; 2] = [program.global(), program.nth_global(1)];
    let pane = program.opened(&mut desk, 200, 100);

    assert_eq!(desk.areas(), [Rect::new(400, 350, 200, 100)]);

    pane.toplevel.set_fullscreen(Some(&screens[1]));
    desk.talk(&mut program);

    assert_eq!(desk.areas()[0].origin, SECOND.origin);
}

#[test]
fn windows_come_back_to_a_screen_that_was_gone_for_a_while() {
    let mut desk = with_two();

    let mut program = desk.enter();

    point_at_the_second(&mut desk);
    program.opened(&mut desk, 200, 100);
    desk.shell.show_on(vec![screen("DP-1", 1.0)]);

    assert!(FIRST.contains(&desk.areas()[0]));

    desk.shell
        .show_on(vec![screen("DP-2", 1.0), screen("DP-1", 1.0)]);

    assert_eq!(desk.areas(), [Rect::new(1400, 350, 200, 100)]);
    assert_eq!(desk.shell.area_of("DP-1"), Some(FIRST));
}

#[test]
fn a_screen_that_changes_stays_the_same_screen_to_programs() {
    let mut desk = with_two();

    let mut program = desk.enter();

    let _outputs: [WlOutput; 2] = [program.global(), program.nth_global(1)];

    desk.talk(&mut program);

    let known = program.heard.globals.len();
    let told = program.heard.screens.len();

    desk.shell
        .show_on(vec![screen("DP-1", 2.0), screen("DP-2", 1.0)]);
    desk.talk(&mut program);

    assert_eq!(program.heard.globals.len(), known);
    assert_eq!(program.heard.screens.len(), told + 2);
    assert_eq!(desk.shell.area_of("DP-2").unwrap().origin.x, 500);
}

#[test]
fn a_panel_put_nowhere_in_particular_moves_to_the_screen_that_is_left() {
    let mut desk = with_two();

    let mut program = desk.let_in(Guest::Part);

    program.shown_part(&mut desk, parts::free_panel);

    assert_eq!(desk.areas(), [Rect::new(0, 0, 1000, 32)]);

    desk.shell.show_on(vec![screen("DP-2", 1.25)]);
    desk.talk(&mut program);

    assert_eq!(program.heard.closed, 0);
    assert_eq!(
        program.heard.told_sizes.last().map(|told| told.1),
        Some(800)
    );
}

#[test]
fn a_panel_put_on_a_screen_stays_there_and_goes_with_it() {
    let mut desk = with_two();

    let mut program = desk.let_in(Guest::Part);
    let main = || Shown {
        is_main: true,
        ..screen("DP-2", 1.0)
    };

    program.shown_part(&mut desk, parts::panel);
    desk.shell.show_on(vec![screen("DP-1", 1.0), main()]);
    desk.talk(&mut program);

    let first = desk.shell.area_of("DP-1").unwrap();

    assert_ne!(first.origin, FIRST.origin);
    assert_eq!(desk.areas()[0].origin, first.origin);
    assert_eq!(program.heard.closed, 0);

    desk.shell.show_on(vec![main()]);
    desk.talk(&mut program);

    assert_eq!(program.heard.closed, 1);
}

#[test]
fn an_overlay_put_nowhere_in_particular_comes_where_the_pointer_is() {
    let mut desk = with_two();

    let mut program = desk.let_in(Guest::Part);

    point_at_the_second(&mut desk);
    program.shown_part(&mut desk, parts::free_overlay);

    assert!(SECOND.contains(&desk.areas()[0]));

    desk.shell
        .show_on(vec![screen("DP-1", 1.0), screen("DP-2", 1.0)]);
    desk.talk(&mut program);

    assert!(SECOND.contains(&desk.areas()[0]));
}

#[test]
fn a_program_that_hears_too_late_of_a_lost_screen_is_not_cut_off() {
    let mut desk = with_two();

    let mut program = desk.enter();

    desk.shell.show_on(vec![screen("DP-1", 1.0)]);

    let _gone: WlOutput = program.nth_global(1);

    assert!(desk.is_heard_by(&mut program));

    desk.shell.time_is(Duration::from_secs(60));

    assert!(desk.is_heard_by(&mut program));
}

#[test]
fn a_window_is_told_the_room_there_is_again_once_it_is_moved_to_another_screen() {
    let mut desk = Desk::new();

    desk.shell
        .show_on(vec![screen("DP-1", 1.0), screen("DP-2", 2.0)]);

    let mut program = desk.enter();

    let _pointer = program.seat();
    let pane = program.opened(&mut desk, 200, 100);
    let area = desk.areas()[0];

    assert_eq!(program.heard.bounds, [(1000, 800)]);

    desk.point_at(area.origin.x + 100, area.origin.y + 10);
    desk.press(LEFT);
    pane.toplevel._move(&program.global(), 0);
    desk.talk(&mut program);
    desk.point_at(1200, 100);
    desk.talk(&mut program);

    assert_eq!(program.heard.bounds, [(1000, 800), (500, 400)]);

    desk.point_at(1220, 120);
    desk.release(LEFT);
    desk.talk(&mut program);

    assert_eq!(program.heard.bounds, [(1000, 800), (500, 400)]);
}

#[test]
fn a_window_is_told_the_room_there_is_again_once_a_panel_or_the_scale_changes_it() {
    let mut desk = Desk::new();

    let mut shell = desk.let_in(Guest::Part);
    let mut program = desk.enter();

    program.opened(&mut desk, 200, 100);

    let panel = shell.shown_part(&mut desk, parts::panel);

    desk.talk(&mut program);

    assert_eq!(program.heard.bounds, [(1000, 800), (1000, 768)]);

    desk.shell.show_on(vec![screen("DP-1", 2.0)]);
    desk.talk(&mut program);

    assert_eq!(program.heard.bounds.last(), Some(&(500, 368)));

    let told = program.heard.bounds.len();

    desk.shell.show_on(vec![screen("DP-1", 2.0)]);
    desk.talk(&mut program);

    assert_eq!(program.heard.bounds.len(), told);

    panel.raw.destroy();
    desk.talk(&mut shell);
    desk.talk(&mut program);

    assert_eq!(program.heard.bounds.last(), Some(&(500, 400)));
}

#[test]
fn a_pointer_that_names_a_place_reaches_every_screen() {
    let mut desk = with_two();
    let place = |desk: &mut Desk, across: f64, down: f64| {
        desk.hear(Input::PointedAt { across, down });

        let at = desk.shell.pointer().unwrap().at;

        (at.x, at.y)
    };

    assert_eq!(place(&mut desk, 0.0, 0.0), (0, 0));
    assert_eq!(place(&mut desk, 0.75, 0.5), (1500, 400));
    assert_eq!(place(&mut desk, 1.0, 1.0), (1999, 799));
}

#[test]
fn keys_belong_to_the_screen_typed_into_and_the_pointer_and_fingers_to_the_one_they_are_on() {
    let mut desk = with_two();
    let key = Input::Key {
        code: 30,
        is_pressed: true,
    };
    let moved = Input::moved(1.0, 0.0);

    let mut program = desk.enter();

    point_at_the_second(&mut desk);

    assert_eq!(desk.shell.screen_answering(key).unwrap(), "DP-2");

    let _pane = program.opened(&mut desk, 200, 100);

    desk.point_at(500, 400);

    assert_eq!(desk.shell.screen_answering(key).unwrap(), "DP-2");
    assert_eq!(desk.shell.screen_answering(moved).unwrap(), "DP-1");

    let touched = Input::Touch(Touch::Lifts { finger: 0 });

    assert_eq!(desk.shell.screen_answering(touched).unwrap(), "DP-1");
}
