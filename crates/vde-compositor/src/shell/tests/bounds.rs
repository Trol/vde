use std::sync::Arc;

use super::{Desk, Guest, LEFT, Pointed, Program};
use crate::shell::{Visitor, tally::Tally};

const MOST: u32 = 3;
const NO_MEMORY: u32 = 2;

fn bounded(desk: &mut Desk) -> Program {
    desk.let_in_as(Visitor {
        tally: Arc::new(Tally::up_to(MOST, MOST)),
        ..Guest::Program.into()
    })
}

fn assert_cut_off(desk: &mut Desk, program: &mut Program, by: &str) {
    assert!(!desk.is_heard_by(program));
    assert_eq!(program.fault(), Some((by.to_owned(), NO_MEMORY)));
}

#[test]
fn who_makes_more_surfaces_than_a_program_may_is_cut_off_alone() {
    let mut desk = Desk::new();

    let mut greedy = bounded(&mut desk);
    let mut modest = bounded(&mut desk);

    let _surfaces = [(); MOST as usize].map(|()| greedy.surface());
    let _others = [(); MOST as usize].map(|()| modest.surface());

    desk.talk(&mut greedy);

    let _one_more = greedy.surface();

    assert_cut_off(&mut desk, &mut greedy, "wl_surface");
    desk.talk(&mut modest);
}

#[test]
fn who_holds_more_files_than_a_program_may_is_cut_off_alone() {
    let mut desk = Desk::new();

    let mut greedy = bounded(&mut desk);
    let mut modest = bounded(&mut desk);

    let _buffers = [(); MOST as usize + 1].map(|()| greedy.buffer(1, 1));
    let _buffer = modest.buffer(1, 1);

    assert_cut_off(&mut desk, &mut greedy, "wl_shm");
    desk.talk(&mut modest);
}

#[test]
fn what_a_program_gave_back_no_longer_counts() {
    let mut desk = Desk::new();

    let mut program = bounded(&mut desk);

    for _ in 0..5 * MOST {
        let surface = program.surface();
        let (pool, buffer) = program.pool_and_buffer(1, 1);

        desk.talk(&mut program);
        surface.destroy();
        buffer.destroy();
        pool.destroy();
        desk.talk(&mut program);
    }
}

#[test]
fn a_program_that_is_busy_is_not_thrown_out_while_the_mouse_moves_over_it() {
    const MOVES: usize = 20_000;

    let mut desk = Desk::new();

    let mut program = desk.enter();

    let (_keyboard, _pointer) = program.seat();
    let _pane = program.opened(&mut desk, 300, 200);

    desk.talk(&mut program);

    let area = desk.areas()[0];

    for at in 0..MOVES {
        desk.point_at(area.origin.x + 10 + at as i32 % 200, area.origin.y + 10);

        let _ = desk.display.flush_clients();
    }

    desk.press(LEFT);

    for _ in 0..MOVES {
        desk.talk(&mut program);

        if matches!(program.heard.pointed.last(), Some(Pointed::Button { .. })) {
            return;
        }
    }

    panic!("the click never came");
}
