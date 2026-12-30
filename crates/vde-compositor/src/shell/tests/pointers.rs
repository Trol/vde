use vde_input::Input;
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::{
        wl_compositor::WlCompositor, wl_pointer::WlPointer, wl_region::WlRegion, wl_seat::WlSeat,
    },
};
use wayland_protocols::wp::{
    cursor_shape::v1::client::{
        wp_cursor_shape_device_v1::{self, WpCursorShapeDeviceV1},
        wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    },
    pointer_constraints::zv1::client::{
        zwp_confined_pointer_v1::{self, ZwpConfinedPointerV1},
        zwp_locked_pointer_v1::{self, ZwpLockedPointerV1},
        zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1},
    },
    pointer_warp::v1::client::wp_pointer_warp_v1::WpPointerWarpV1,
    relative_pointer::zv1::client::{
        zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
        zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
    },
};

use super::{Desk, Heard, LEFT, Look, Pane, Pointed, Program};
use crate::shell::Shape;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    Begins,
    Ends,
    By(f64, f64),
}

impl Dispatch<ZwpLockedPointerV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ZwpLockedPointerV1,
        event: zwp_locked_pointer_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        heard.held.push(match event {
            zwp_locked_pointer_v1::Event::Locked => Held::Begins,
            _ => Held::Ends,
        });
    }
}

impl Dispatch<ZwpConfinedPointerV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ZwpConfinedPointerV1,
        event: zwp_confined_pointer_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        heard.held.push(match event {
            zwp_confined_pointer_v1::Event::Confined => Held::Begins,
            _ => Held::Ends,
        });
    }
}

impl Dispatch<ZwpRelativePointerV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ZwpRelativePointerV1,
        event: zwp_relative_pointer_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = event {
            heard.held.push(Held::By(dx, dy));
        }
    }
}

delegate_noop!(Heard: ZwpPointerConstraintsV1);
delegate_noop!(Heard: ZwpRelativePointerManagerV1);
delegate_noop!(Heard: WpPointerWarpV1);
delegate_noop!(Heard: WpCursorShapeManagerV1);
delegate_noop!(Heard: WpCursorShapeDeviceV1);

struct Game {
    desk: Desk,
    program: Program,
    pane: Pane,
    pointer: WlPointer,
    holds: ZwpPointerConstraintsV1,
}

fn game() -> Game {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let (_, pointer) = program.seat();
    let pane = program.opened(&mut desk, 400, 400);
    let holds = program.global();

    desk.point_at(500, 400);
    desk.talk(&mut program);

    Game {
        desk,
        program,
        pane,
        pointer,
        holds,
    }
}

impl Game {
    fn moves(&mut self, right: f64, down: f64) {
        self.desk.hear(Input::moved(right, down));
        self.desk.talk(&mut self.program);
    }

    fn place(&self) -> [f64; 2] {
        self.desk.shell.pointer().unwrap().exactly_at
    }
}

#[test]
fn a_pointer_that_is_locked_stays_and_its_movement_is_told() {
    let mut game = game();

    let relatives: ZwpRelativePointerManagerV1 = game.program.global();
    let _relative = relatives.get_relative_pointer(&game.pointer, &game.program.handle, ());
    let lock = game.holds.lock_pointer(
        &game.pane.surface,
        &game.pointer,
        None,
        Lifetime::Persistent,
        &game.program.handle,
        (),
    );

    game.desk.talk(&mut game.program);

    let motions = game.program.heard.pointed.len();

    game.moves(5.5, -3.0);

    assert_eq!(game.program.heard.held, [Held::Begins, Held::By(5.5, -3.0)]);
    assert_eq!(game.place(), [500.0, 400.0]);
    assert_eq!(game.program.heard.pointed.len(), motions);

    lock.set_cursor_position_hint(10.0, 20.0);
    lock.destroy();
    game.desk.talk(&mut game.program);

    assert_eq!(game.place(), [310.0, 220.0]);

    game.moves(1.0, 1.0);

    assert_eq!(game.place(), [311.0, 221.0]);
}

#[test]
fn a_pointer_is_let_go_of_when_another_window_is_typed_into() {
    let mut game = game();

    let _lock = game.holds.lock_pointer(
        &game.pane.surface,
        &game.pointer,
        None,
        Lifetime::Oneshot,
        &game.program.handle,
        (),
    );

    game.desk.talk(&mut game.program);

    let mut other = game.desk.enter();

    let _other = other.opened(&mut game.desk, 100, 100);

    game.desk.talk(&mut game.program);

    assert_eq!(game.program.heard.held, [Held::Begins, Held::Ends]);

    game.moves(9.0, 0.0);

    assert_eq!(game.place(), [509.0, 400.0]);
}

#[test]
fn a_pointer_that_is_confined_does_not_leave_its_part_of_the_window() {
    let mut game = game();

    let region: WlRegion = game
        .program
        .global::<WlCompositor>()
        .create_region(&game.program.handle, ());

    region.add(100, 100, 150, 400);

    let _confined = game.holds.confine_pointer(
        &game.pane.surface,
        &game.pointer,
        Some(&region),
        Lifetime::Persistent,
        &game.program.handle,
        (),
    );

    game.desk.talk(&mut game.program);
    game.moves(500.0, 7.0);

    assert_eq!(game.place(), [500.0, 407.0]);

    game.moves(20.0, 900.0);

    assert_eq!(game.place(), [520.0, 599.0]);

    let twice = game.holds.lock_pointer(
        &game.pane.surface,
        &game.pointer,
        None,
        Lifetime::Persistent,
        &game.program.handle,
        (),
    );

    assert!(!game.desk.is_heard_by(&mut game.program));

    drop(twice);
}

#[test]
fn a_program_puts_the_pointer_elsewhere_only_within_itself() {
    let mut game = game();

    let warp: WpPointerWarpV1 = game.program.global();

    warp.warp_pointer(&game.pane.surface, &game.pointer, 40.0, 50.0, 0);
    game.desk.talk(&mut game.program);

    assert_eq!(game.place(), [340.0, 250.0]);

    warp.warp_pointer(&game.pane.surface, &game.pointer, 401.0, 50.0, 0);
    game.desk.talk(&mut game.program);

    assert_eq!(game.place(), [340.0, 250.0]);
}

#[test]
fn a_program_names_the_shape_of_the_pointer_while_it_is_pointed_at() {
    let mut game = game();

    let shapes: WpCursorShapeManagerV1 = game.program.global();
    let shape = shapes.get_pointer(&game.pointer, &game.program.handle, ());

    shape.set_shape(0, wp_cursor_shape_device_v1::Shape::Text);
    game.desk.talk(&mut game.program);

    assert_eq!(
        game.desk.shell.pointer().unwrap().look,
        Look::Shape(Shape::Text)
    );

    game.desk.point_at(5, 5);
    shape.set_shape(0, wp_cursor_shape_device_v1::Shape::Wait);
    game.desk.talk(&mut game.program);

    assert_eq!(game.desk.shell.pointer().unwrap().look, Look::ARROW);
}

#[test]
fn asking_for_a_pointer_never_takes_it_from_another_program() {
    let mut game = game();

    game.desk.press(LEFT);
    game.desk.talk(&mut game.program);
    game.program.heard.pointed.clear();

    let mut bystander = game.desk.enter();

    let _their_seat = bystander.seat();

    game.desk.talk(&mut bystander);
    game.desk.hear(Input::moved(5.0, 3.0));
    game.desk.release(LEFT);
    game.desk.talk(&mut game.program);
    game.desk.talk(&mut bystander);

    assert!(!game.program.heard.pointed.contains(&Pointed::Leave));
    assert!(
        game.program
            .heard
            .pointed
            .iter()
            .any(|event| matches!(event, Pointed::Motion { .. }))
    );
    assert!(game.program.heard.pointed.contains(&Pointed::Button {
        code: LEFT.into(),
        is_pressed: false,
    }));
    assert!(bystander.heard.pointed.is_empty());

    game.program.heard.pointed.clear();

    let seat: WlSeat = game.program.global();
    let _second = seat.get_pointer(&game.program.handle, ());

    game.desk.talk(&mut game.program);

    assert_eq!(
        game.program.heard.pointed,
        [Pointed::Enter { x: 205.0, y: 203.0 }]
    );
}
