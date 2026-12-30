use std::time::Duration;

use vde_core::Rect;
use vde_protocol::client::{
    vde_shell_surface_v1::{Hiding, VdeShellSurfaceV1},
    vde_shell_v1::{Edge, VdeShellV1},
};
use wayland_client::{
    QueueHandle,
    protocol::{wl_output::WlOutput, wl_surface::WlSurface},
};

use super::{Desk, Heard, parts::PART};

fn floating(
    shell: &VdeShellV1,
    surface: &WlSurface,
    output: &WlOutput,
    handle: &QueueHandle<Heard>,
) -> VdeShellSurfaceV1 {
    let panel = shell.get_panel(surface, Some(output), Edge::Bottom, 40, handle, ());

    panel.float(8, 12);
    panel
}

fn hiding(
    shell: &VdeShellV1,
    surface: &WlSurface,
    output: &WlOutput,
    handle: &QueueHandle<Heard>,
) -> VdeShellSurfaceV1 {
    let panel = shell.get_panel(surface, Some(output), Edge::Bottom, 40, handle, ());

    panel.hide(Hiding::Always);
    panel
}

fn seen(desk: &mut Desk) -> Vec<Rect> {
    desk.shell.was_stale(Duration::ZERO);
    desk.areas()
}

#[test]
fn a_panel_that_floats_is_larger_but_keeps_windows_off_no_more_than_its_thickness() {
    let mut desk = Desk::new();

    let mut shell = desk.let_in(PART);
    let mut program = desk.enter();

    let _panel = shell.shown_part(&mut desk, floating);
    let pane = program.opened(&mut desk, 100, 100);

    assert!(seen(&mut desk).contains(&Rect::new(0, 740, 1000, 60)));
    assert!(shell.heard.crowded.is_empty());

    pane.toplevel.set_maximized();
    desk.talk(&mut program);

    let (width, height, _) = *program.heard.configured.last().unwrap();

    assert_eq!((width, height), (1000, 760));

    program.show(&pane, width, height);
    desk.talk(&mut program);
    seen(&mut desk);
    desk.talk(&mut shell);

    assert_eq!(shell.heard.crowded, [true]);

    pane.toplevel.unset_maximized();
    desk.talk(&mut program);
    program.show(&pane, 100, 100);
    desk.talk(&mut program);
    seen(&mut desk);
    desk.talk(&mut shell);

    assert_eq!(shell.heard.crowded, [true, false]);
}

#[test]
fn a_panel_that_hides_takes_no_place_and_is_there_while_the_pointer_is_at_its_edge() {
    let mut desk = Desk::new();

    let mut shell = desk.let_in(PART);
    let mut program = desk.enter();

    let bar = Rect::new(0, 760, 1000, 40);

    desk.point_at(500, 300);

    let panel = shell.shown_part(&mut desk, hiding);
    let pane = program.opened(&mut desk, 100, 100);

    pane.toplevel.set_maximized();
    desk.talk(&mut program);

    let (width, height, _) = *program.heard.configured.last().unwrap();

    assert_eq!((width, height), (1000, 800));
    assert!(!seen(&mut desk).contains(&bar));

    desk.point_at(500, 790);

    assert!(!seen(&mut desk).contains(&bar));

    desk.point_at(500, 799);

    assert!(seen(&mut desk).contains(&bar));

    desk.point_at(500, 770);

    assert!(seen(&mut desk).contains(&bar));

    desk.point_at(500, 500);

    assert!(!seen(&mut desk).contains(&bar));

    panel.raw.stay(1);
    desk.talk(&mut shell);

    assert!(seen(&mut desk).contains(&bar));
}
