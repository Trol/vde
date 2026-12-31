use std::{
    fs::File,
    os::{
        fd::{AsFd, OwnedFd},
        unix::fs::FileExt,
    },
};

use rustix::{
    fs::{MemfdFlags, memfd_create},
    pipe::pipe,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_wlr::gamma_control::v1::client::{
    zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1,
    zwlr_gamma_control_v1::{self, ZwlrGammaControlV1},
};

use super::{Desk, Heard, Program, offering::nobody_gets, screen};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GammaEvent {
    Length(u32),
    Failed,
}

impl Dispatch<ZwlrGammaControlV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ZwlrGammaControlV1,
        event: zwlr_gamma_control_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_gamma_control_v1::Event::GammaSize { size } => {
                heard.gamma.push(GammaEvent::Length(size));
            }

            zwlr_gamma_control_v1::Event::Failed => heard.gamma.push(GammaEvent::Failed),
            _ => {}
        }
    }
}

delegate_noop!(Heard: ZwlrGammaControlManagerV1);

fn two_screens() -> Desk {
    let mut desk = Desk::new();

    desk.shell
        .show_on(vec![screen("DP-1", 1.0), screen("HDMI-1", 1.0)]);
    desk.shell.takes_tables("DP-1", Some(2));
    desk
}

fn control(program: &Program, screen: usize) -> ZwlrGammaControlV1 {
    program
        .global::<ZwlrGammaControlManagerV1>()
        .get_gamma_control(&program.nth_global(screen), &program.handle, ())
}

fn written(steps: &[u16]) -> OwnedFd {
    let memory = File::from(memfd_create("table", MemfdFlags::CLOEXEC).unwrap());
    let bytes: Vec<u8> = steps.iter().flat_map(|step| step.to_ne_bytes()).collect();

    memory.write_all_at(&bytes, 0).unwrap();
    memory.into()
}

#[test]
fn a_table_is_shown_while_its_program_holds_the_screen_and_no_longer() {
    let mut desk = two_screens();

    let mut program = desk.enter();

    let held = control(&program, 0);

    desk.talk(&mut program);

    assert_eq!(program.heard.gamma, [GammaEvent::Length(2)]);
    assert!(desk.shell.table_lent_to("DP-1").is_none());

    held.set_gamma(written(&[1, 2, 3, 4, 5, 6]).as_fd());
    desk.talk(&mut program);

    assert_eq!(
        desk.shell.table_lent_to("DP-1").unwrap()[..],
        [[1, 3, 5], [2, 4, 6]]
    );
    assert!(desk.shell.table_lent_to("HDMI-1").is_none());

    held.destroy();
    desk.talk(&mut program);

    assert!(desk.shell.table_lent_to("DP-1").is_none());
}

#[test]
fn one_program_holds_a_screen_and_none_holds_one_that_has_no_table() {
    let mut desk = two_screens();

    let mut first = desk.enter();
    let mut second = desk.enter();
    let _held = control(&first, 0);

    desk.talk(&mut first);

    let _refused = control(&second, 0);
    let _without = control(&second, 1);

    desk.talk(&mut second);

    assert_eq!(first.heard.gamma, [GammaEvent::Length(2)]);
    assert_eq!(second.heard.gamma, [GammaEvent::Failed, GammaEvent::Failed]);
}

#[test]
fn a_screen_that_goes_or_takes_its_table_no_longer_is_let_go_of() {
    let mut desk = two_screens();

    let mut program = desk.enter();

    desk.shell.takes_tables("HDMI-1", Some(2));

    let first = control(&program, 0);
    let second = control(&program, 1);

    first.set_gamma(written(&[0; 6]).as_fd());
    second.set_gamma(written(&[0; 6]).as_fd());
    desk.talk(&mut program);
    program.heard.gamma.clear();

    desk.shell.takes_tables("DP-1", None);
    desk.shell.show_on(vec![screen("DP-1", 1.0)]);
    desk.talk(&mut program);

    assert_eq!(
        program.heard.gamma,
        [GammaEvent::Failed, GammaEvent::Failed]
    );
    assert!(desk.shell.table_lent_to("DP-1").is_none());
    assert!(desk.shell.table_lent_to("HDMI-1").is_none());
}

#[test]
fn a_table_too_short_or_in_a_pipe_ends_the_program_and_is_not_waited_for() {
    let (nothing_comes, _kept_open) = pipe().unwrap();

    for wrong in [written(&[0; 5]), nothing_comes] {
        let mut desk = two_screens();

        let mut program = desk.enter();

        let held = control(&program, 0);

        held.set_gamma(wrong.as_fd());

        assert!(!desk.is_heard_by(&mut program));
        assert_eq!(
            program.fault(),
            Some((
                "zwlr_gamma_control_v1".to_owned(),
                zwlr_gamma_control_v1::Error::InvalidGamma as u32
            ))
        );
        assert!(desk.shell.table_lent_to("DP-1").is_none());
    }
}

#[test]
fn a_table_is_shown_no_longer_once_that_is_turned_off() {
    let mut desk = two_screens();

    let mut program = desk.enter();

    let held = control(&program, 0);

    held.set_gamma(written(&[0; 6]).as_fd());
    desk.talk(&mut program);
    desk.shell
        .offers(nobody_gets::<ZwlrGammaControlManagerV1>());
    desk.talk(&mut program);

    assert_eq!(
        program.heard.gamma,
        [GammaEvent::Length(2), GammaEvent::Failed]
    );
    assert!(desk.shell.table_lent_to("DP-1").is_none());
}
