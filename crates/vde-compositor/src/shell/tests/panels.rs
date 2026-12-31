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

use super::{Desk, Heard, LEFT, Program, parts::PART};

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
fn a_panel_that_floats_and_makes_no_way_keeps_windows_off_where_it_floats() {
    let mut desk = Desk::new();

    let mut shell = desk.let_in(PART);
    let mut program = desk.enter();

    let panel = shell.shown_part(&mut desk, floating);
    let pane = program.opened(&mut desk, 100, 100);

    pane.toplevel.set_maximized();
    desk.talk(&mut program);

    for (clears, high) in [(16, 744), (0, 760)] {
        panel.raw.clear(clears);
        desk.talk(&mut shell);
        desk.talk(&mut program);

        let (width, height, _) = *program.heard.configured.last().unwrap();

        assert_eq!((width, height), (1000, high));
    }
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

#[test]
fn a_panel_that_hides_comes_for_what_is_dragged_to_its_edge_but_not_for_a_button_that_is_held() {
    let mut desk = Desk::new();

    let mut shell = desk.let_in(PART);
    let mut program = desk.enter();

    let bar = Rect::new(0, 760, 1000, 40);

    desk.point_at(500, 300);

    let _panel = shell.shown_part(&mut desk, hiding);
    let pane = program.opened(&mut desk, 1000, 700);
    let (manager, device) = program.clipboard();
    let source = manager.create_data_source(&program.handle, ());

    desk.point_at(500, 400);
    desk.press(LEFT);
    desk.point_at(500, 799);

    assert!(!seen(&mut desk).contains(&bar));

    device.start_drag(Some(&source), &pane.surface, None, 0);
    desk.talk(&mut program);
    desk.point_at(500, 799);

    assert!(seen(&mut desk).contains(&bar));
}

#[test]
fn a_window_gives_a_panel_its_place_only_once_the_panel_has_come_back() {
    let mut desk = Desk::moving();

    let mut shell = desk.let_in(PART);
    let mut program = desk.enter();

    let panel = shell.shown_part(&mut desk, floating);
    let pane = program.opened(&mut desk, 100, 100);

    panel.raw.hide(Hiding::WhenTouched);
    desk.talk(&mut shell);
    pane.toplevel.set_maximized();
    desk.talk(&mut program);
    program.show(&pane, 1000, 800);
    desk.talk(&mut program);
    desk.at(Duration::from_millis(1_000));

    panel.raw.thicken(40);
    panel.raw.float(8, 12);
    panel.raw.hide(Hiding::Never);
    desk.talk(&mut shell);
    desk.at(Duration::from_millis(2_000));
    desk.talk(&mut program);

    let told = |program: &Program| {
        let (width, height, _) = *program.heard.configured.last().unwrap();

        (width, height)
    };

    assert_eq!(told(&program), (1000, 800));

    desk.at(Duration::from_millis(2_050));
    desk.talk(&mut program);

    assert_eq!(told(&program), (1000, 800));

    desk.at(Duration::from_millis(3_000));
    desk.talk(&mut program);

    assert_eq!(told(&program), (1000, 760));

    program.show(&pane, 1000, 760);
    desk.talk(&mut program);
    desk.at(Duration::from_millis(3_010));

    assert!(desk.pictures().contains(&Rect::new(0, 0, 1000, 760)));
}

#[test]
fn a_panel_keeps_to_its_edge_while_its_picture_is_of_another_size() {
    let mut desk = Desk::new();

    let mut shell = desk.let_in(PART);

    let panel = shell.shown_part(&mut desk, floating);

    panel.raw.float(0, 0);
    desk.talk(&mut shell);

    assert!(seen(&mut desk).contains(&Rect::new(0, 740, 1000, 60)));
}

#[test]
fn a_panel_is_made_thicker_and_let_go_of_while_it_is_shown() {
    let mut desk = Desk::new();

    let mut shell = desk.let_in(PART);
    let mut program = desk.enter();

    let panel = shell.shown_part(&mut desk, floating);
    let pane = program.opened(&mut desk, 100, 100);

    pane.toplevel.set_maximized();
    panel.raw.thicken(60);
    panel.raw.float(0, 0);
    desk.talk(&mut shell);
    desk.talk(&mut program);

    let (width, height, _) = *program.heard.configured.last().unwrap();

    assert_eq!((width, height), (1000, 740));
    assert!(
        shell
            .heard
            .told_sizes
            .last()
            .is_some_and(|(_, width, height)| (*width, *height) == (1000, 60))
    );
}

#[test]
fn a_window_that_was_given_the_place_of_a_panel_is_never_stretched_into_it() {
    let mut desk = Desk::moving();

    let mut shell = desk.let_in(PART);
    let mut program = desk.enter();

    let panel = shell.shown_part(&mut desk, floating);

    desk.at(Duration::ZERO);
    desk.at(Duration::from_millis(500));

    let pane = program.opened(&mut desk, 100, 100);

    pane.toplevel.set_maximized();
    desk.talk(&mut program);
    program.show(&pane, 1000, 760);
    desk.talk(&mut program);
    desk.at(Duration::from_millis(600));
    desk.at(Duration::from_millis(2_000));

    panel.raw.hide(Hiding::WhenTouched);
    desk.talk(&mut shell);
    desk.at(Duration::from_millis(2_010));
    desk.talk(&mut program);
    program.show(&pane, 1000, 800);
    desk.talk(&mut program);

    for now in [2_020, 2_100, 4_000] {
        desk.at(Duration::from_millis(now));

        assert!(desk.pictures().contains(&Rect::new(0, 0, 1000, 800)));
    }

    panel.raw.hide(Hiding::Never);
    desk.talk(&mut shell);
    desk.at(Duration::from_millis(4_010));

    assert!(desk.pictures().contains(&Rect::new(0, 0, 1000, 800)));
}
