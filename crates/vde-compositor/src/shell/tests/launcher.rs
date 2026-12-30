use std::time::Duration;

use vde_input::Input;
use vde_protocol::client::{
    vde_launcher_v1::{self, VdeLauncherV1},
    vde_shell_v1::VdeShellV1,
};
use wayland_client::{Connection, Dispatch, QueueHandle};

use super::{
    Desk, Heard, LETTER, Program, SHIFT, Typed,
    parts::{PART, overlay},
};

impl Dispatch<VdeLauncherV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &VdeLauncherV1,
        event: vde_launcher_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let vde_launcher_v1::Event::Asked = event {
            heard.asked += 1;
        }
    }
}

fn launcher(desk: &mut Desk) -> Program {
    let mut launcher = desk.let_in(PART);

    launcher
        .global::<VdeShellV1>()
        .get_launcher(&launcher.handle, ());
    desk.talk(&mut launcher);
    launcher
}

#[test]
fn a_launcher_is_asked_once_until_it_came_and_closed_when_it_is_asked_for_again() {
    let mut desk = Desk::new();
    let mut launcher = launcher(&mut desk);

    desk.shell.open_the_launcher();
    desk.shell.open_the_launcher();
    desk.talk(&mut launcher);

    assert_eq!(launcher.heard.asked, 1);

    let part = launcher.shown_part(&mut desk, overlay);

    desk.shell.open_the_launcher();
    desk.talk(&mut launcher);

    assert_eq!((launcher.heard.asked, launcher.heard.closed), (1, 1));
    assert!(desk.areas().is_empty());

    part.raw.destroy();
    desk.shell.open_the_launcher();
    desk.talk(&mut launcher);

    assert_eq!(launcher.heard.asked, 2);
}

fn typed(program: &Program) -> Vec<(u32, bool)> {
    program
        .heard
        .typed
        .iter()
        .filter_map(|typed| match typed {
            Typed::Key { code, is_pressed } => Some((*code, *is_pressed)),
            _ => None,
        })
        .collect()
}

impl Desk {
    fn key(&mut self, code: u16, is_pressed: bool, second: u64) {
        self.shell
            .hear(Input::Key { code, is_pressed }, Duration::from_secs(second));
    }
}

#[test]
fn what_is_typed_before_the_launcher_came_is_typed_into_it_and_nowhere_else() {
    let mut desk = Desk::new();
    let mut program = desk.enter();
    let mut launcher = launcher(&mut desk);

    let _keys = (program.seat(), launcher.seat());

    desk.talk(&mut program);

    let _pane = program.opened(&mut desk, 100, 100);

    desk.key(SHIFT, true, 0);
    desk.shell.open_the_launcher();
    desk.key(SHIFT, false, 0);
    desk.key(LETTER, true, 1);
    desk.key(LETTER, false, 1);
    desk.talk(&mut program);

    assert_eq!(typed(&program), [(SHIFT.into(), true)]);

    let _part = launcher.shown_part(&mut desk, overlay);

    desk.talk(&mut program);

    assert_eq!(typed(&program), [(SHIFT.into(), true)]);
    assert_eq!(
        typed(&launcher),
        [
            (SHIFT.into(), false),
            (LETTER.into(), true),
            (LETTER.into(), false)
        ]
    );
}

#[test]
fn what_was_typed_for_a_launcher_that_never_comes_is_lost_and_keys_work_again() {
    let mut desk = Desk::new();
    let mut program = desk.enter();
    let mut launcher = launcher(&mut desk);

    let _keys = program.seat();

    desk.talk(&mut program);

    let _pane = program.opened(&mut desk, 100, 100);

    desk.key(SHIFT, true, 0);
    desk.shell.open_the_launcher();
    desk.key(SHIFT, false, 1);
    desk.key(LETTER, true, 1);
    desk.key(LETTER, false, 1);
    desk.key(LETTER, true, 5);
    desk.talk(&mut program);

    assert_eq!(
        typed(&program),
        [
            (SHIFT.into(), true),
            (SHIFT.into(), false),
            (LETTER.into(), true)
        ]
    );

    desk.shell.open_the_launcher();
    desk.talk(&mut launcher);

    assert_eq!(launcher.heard.asked, 2);
}

#[test]
fn another_part_may_ask_for_the_launcher() {
    let mut desk = Desk::new();
    let mut launcher = launcher(&mut desk);
    let mut panel = desk.let_in(PART);

    panel.global::<VdeShellV1>().open_launcher();
    desk.talk(&mut panel);
    desk.talk(&mut launcher);

    assert_eq!(launcher.heard.asked, 1);
}

#[test]
fn nothing_happens_while_there_is_no_launcher_and_the_next_one_is_asked_anew() {
    let mut desk = Desk::new();

    desk.shell.open_the_launcher();

    let mut first = launcher(&mut desk);

    desk.shell.open_the_launcher();
    desk.talk(&mut first);
    drop(first);

    let mut second = launcher(&mut desk);

    desk.shell.open_the_launcher();
    desk.talk(&mut second);

    assert_eq!(second.heard.asked, 1);
}
