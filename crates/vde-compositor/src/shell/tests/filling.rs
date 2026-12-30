use std::time::Duration;

use vde_core::DmaBuf;
use wayland_client::protocol::{wl_compositor::WlCompositor, wl_region::WlRegion};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

use super::{Desk, Pane, Program, Stale, screen};

const WHOLE: (i32, i32) = (1000, 800);

fn filled(desk: &mut Desk, program: &mut Program) -> Pane {
    let pane = program.opened(desk, 10, 10);

    pane.toplevel.set_fullscreen(None);
    desk.talk(program);
    pane.surface
        .set_opaque_region(Some(&region(program, |region| {
            region.add(0, 0, WHOLE.0, WHOLE.1);
        })));
    program.show(&pane, WHOLE.0, WHOLE.1);
    desk.talk(program);
    settle(desk);
    pane
}

fn region(program: &Program, shape: impl FnOnce(&WlRegion)) -> WlRegion {
    let region = program
        .global::<WlCompositor>()
        .create_region(&program.handle, ());

    shape(&region);
    region
}

fn settle(desk: &mut Desk) -> Stale {
    desk.shell.was_stale(Duration::ZERO)
}

#[test]
fn a_new_picture_makes_only_the_screens_it_is_on_stale() {
    let mut desk = Desk::new();

    desk.shell
        .show_on(vec![screen("DP-1", 1.0), screen("DP-2", 1.0)]);

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);

    assert_eq!(settle(&mut desk), Stale::Everywhere);
    assert_eq!(settle(&mut desk), Stale::Nowhere);

    program.show(&pane, 10, 10);
    desk.talk(&mut program);

    let stale = settle(&mut desk);

    assert!(stale.is_on("DP-1"));
    assert!(!stale.is_on("DP-2"));

    program.show(&pane, 12, 10);
    desk.talk(&mut program);

    assert_eq!(settle(&mut desk), Stale::Everywhere);
}

#[test]
fn a_window_put_away_makes_nothing_stale() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);

    pane.toplevel.set_minimized();
    desk.talk(&mut program);
    settle(&mut desk);
    program.show(&pane, 10, 10);
    desk.talk(&mut program);

    assert_eq!(settle(&mut desk), Stale::Nowhere);
}

#[test]
fn what_lies_below_a_window_that_fills_the_screen_makes_nothing_stale() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let below = program.opened(&mut desk, 10, 10);

    settle(&mut desk);

    let pane = filled(&mut desk, &mut program);

    assert!(desk.shell.what_fills("DP-1").is_some());
    assert_eq!(desk.shell.what_fills("DP-2"), None);

    below.surface.attach(Some(&program.buffer(10, 10)), 0, 0);
    below.surface.commit();
    desk.talk(&mut program);

    assert!(!settle(&mut desk).is_on("DP-1"));

    program.show(&pane, WHOLE.0, WHOLE.1);
    desk.talk(&mut program);

    assert!(settle(&mut desk).is_on("DP-1"));
}

#[test]
fn what_fills_a_screen_is_told_which_pictures_are_shown_as_they_are() {
    let mut desk = Desk::with_a_gpu(None);

    let mut program = desk.enter();

    desk.shell
        .shows_as_they_are("DP-1", &[(DmaBuf::XRGB8888, DmaBuf::LINEAR)]);

    let pane = program.opened(&mut desk, 10, 10);

    program
        .global::<ZwpLinuxDmabufV1>()
        .get_surface_feedback(&pane.surface, &program.handle, ());
    desk.talk(&mut program);

    assert_eq!(program.heard.is_direct, [false]);

    pane.toplevel.set_fullscreen(None);
    desk.talk(&mut program);
    program.accept(&pane);
    pane.surface
        .attach(Some(&program.drawn(WHOLE.0, WHOLE.1)), 0, 0);
    pane.surface.commit();
    desk.talk(&mut program);
    settle(&mut desk);
    desk.talk(&mut program);

    assert_eq!(program.heard.is_direct, [false, true, false]);

    pane.toplevel.unset_fullscreen();
    desk.talk(&mut program);
    program.show(&pane, 10, 10);
    desk.talk(&mut program);
    settle(&mut desk);
    desk.talk(&mut program);

    assert_eq!(program.heard.is_direct, [false, true, false, false]);
}

#[test]
fn a_window_one_can_see_through_fills_a_screen_only_where_it_says_it_is_opaque() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = filled(&mut desk, &mut program);
    let with_a_hole = region(&program, |region| {
        region.add(0, 0, WHOLE.0, WHOLE.1);
        region.subtract(5, 5, 1, 1);
    });

    for see_through in [None, Some(&with_a_hole)] {
        assert!(desk.shell.what_fills("DP-1").is_some());

        pane.surface.set_opaque_region(see_through);
        pane.surface.commit();
        desk.talk(&mut program);

        assert_eq!(desk.shell.what_fills("DP-1"), None);

        let whole = region(&program, |region| region.add(0, 0, WHOLE.0, WHOLE.1));

        pane.surface.set_opaque_region(Some(&whole));
        pane.surface.commit();
        desk.talk(&mut program);
    }
}
