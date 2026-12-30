use std::time::Duration;

use vde_protocol::client::{vde_awake_v1::VdeAwakeV1, vde_shell_v1::VdeShellV1};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::{
    ext::idle_notify::v1::client::{
        ext_idle_notification_v1::{self, ExtIdleNotificationV1},
        ext_idle_notifier_v1::ExtIdleNotifierV1,
    },
    wp::idle_inhibit::zv1::client::{
        zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1,
        zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
    },
};

use super::{Desk, Heard, Program, parts::PART};

const fn ms(count: u64) -> Duration {
    Duration::from_millis(count)
}

impl Dispatch<ExtIdleNotificationV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        heard
            .idled
            .push(matches!(event, ext_idle_notification_v1::Event::Idled));
    }
}

delegate_noop!(Heard: ExtIdleNotifierV1);
delegate_noop!(Heard: ZwpIdleInhibitManagerV1);
delegate_noop!(Heard: ZwpIdleInhibitorV1);
delegate_noop!(Heard: VdeAwakeV1);

fn told(desk: &mut Desk, program: &mut Program) -> Vec<bool> {
    desk.talk(program);
    std::mem::take(&mut program.heard.idled)
}

#[test]
fn a_program_is_told_when_nobody_is_here_and_when_someone_is_back() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    desk.shell.time_is(ms(1000));
    program.global::<ExtIdleNotifierV1>().get_idle_notification(
        500,
        &program.global(),
        &program.handle,
        (),
    );

    assert!(told(&mut desk, &mut program).is_empty());
    assert_eq!(desk.shell.has_to_look_at(), Some(ms(1500)));

    desk.shell.someone_is_here(ms(1200));
    desk.shell.time_is(ms(1600));

    assert!(told(&mut desk, &mut program).is_empty());
    assert_eq!(desk.shell.has_to_look_at(), Some(ms(1700)));

    desk.shell.time_is(ms(1700));
    desk.shell.time_is(ms(1800));

    assert_eq!(told(&mut desk, &mut program), [true]);
    assert_eq!(desk.shell.has_to_look_at(), None);

    desk.shell.someone_is_here(ms(1900));
    desk.shell.someone_is_here(ms(1901));

    assert_eq!(told(&mut desk, &mut program), [false]);
}

#[test]
fn a_window_that_is_seen_keeps_the_screens_lit_and_one_put_away_does_not() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);

    desk.shell.rests_after(Some(ms(500)));
    desk.shell.time_is(ms(1000));

    let inhibitor = program
        .global::<ZwpIdleInhibitManagerV1>()
        .create_inhibitor(&pane.surface, &program.handle, ());

    program
        .global::<ExtIdleNotifierV1>()
        .get_input_idle_notification(700, &program.global(), &program.handle, ());
    desk.talk(&mut program);
    desk.shell.was_stale(Duration::ZERO);
    desk.shell.time_is(ms(2000));

    assert!(!desk.shell.is_at_rest());
    assert_eq!(told(&mut desk, &mut program), [true]);

    pane.toplevel.set_minimized();
    desk.talk(&mut program);
    desk.shell.time_is(ms(2499));

    assert!(!desk.shell.is_at_rest());

    desk.shell.time_is(ms(2500));

    assert!(desk.shell.is_at_rest());

    desk.shell.someone_is_here(ms(2600));

    assert!(!desk.shell.is_at_rest());

    inhibitor.destroy();
    desk.talk(&mut program);
    desk.shell.time_is(ms(3100));

    assert!(desk.shell.is_at_rest());
}

#[test]
fn a_part_keeps_the_screens_lit_without_a_window_until_it_lets_go() {
    let mut desk = Desk::new();

    let mut part = desk.let_in(PART);

    desk.shell.rests_after(Some(ms(500)));
    desk.shell.time_is(ms(1000));

    let kept = part
        .global::<VdeShellV1>()
        .keep_awake("Film".to_owned(), &part.handle, ());

    desk.talk(&mut part);
    desk.shell.time_is(ms(5000));

    assert!(!desk.shell.is_at_rest());
    assert_eq!(desk.shell.idle.kept_lit_by.as_deref(), Some("Film"));

    kept.destroy();
    desk.talk(&mut part);
    desk.shell.time_is(ms(5499));

    assert!(!desk.shell.is_at_rest());

    desk.shell.time_is(ms(5500));

    assert!(desk.shell.is_at_rest());
}

#[test]
fn screens_that_never_rest_stay_lit() {
    let mut desk = Desk::new();

    desk.shell.time_is(ms(1000));
    desk.shell.time_is(Duration::from_hours(20));

    assert!(!desk.shell.is_at_rest());
    assert_eq!(desk.shell.has_to_look_at(), None);
}
