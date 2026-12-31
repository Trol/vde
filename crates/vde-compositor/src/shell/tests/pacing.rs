use std::{io::Write, os::unix::net::UnixStream, time::Duration};

use wayland_client::{Proxy, delegate_noop};
use wayland_protocols::wp::{
    alpha_modifier::v1::client::{
        wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1,
        wp_alpha_modifier_v1::WpAlphaModifierV1,
    },
    commit_timing::v1::client::{
        wp_commit_timer_v1::WpCommitTimerV1, wp_commit_timing_manager_v1::WpCommitTimingManagerV1,
    },
    content_type::v1::client::{
        wp_content_type_manager_v1::WpContentTypeManagerV1,
        wp_content_type_v1::{Type, WpContentTypeV1},
    },
    fifo::v1::client::{wp_fifo_manager_v1::WpFifoManagerV1, wp_fifo_v1::WpFifoV1},
    tearing_control::v1::client::{
        wp_tearing_control_manager_v1::WpTearingControlManagerV1,
        wp_tearing_control_v1::{PresentationHint, WpTearingControlV1},
    },
};

use super::{Desk, Heard};
use crate::shell::{
    buffer::Fence,
    pacing::{Beat, Haste},
};

const fn ms(count: u64) -> Duration {
    Duration::from_millis(count)
}

delegate_noop!(Heard: WpFifoManagerV1);
delegate_noop!(Heard: WpFifoV1);
delegate_noop!(Heard: WpCommitTimingManagerV1);
delegate_noop!(Heard: WpCommitTimerV1);
delegate_noop!(Heard: WpContentTypeManagerV1);
delegate_noop!(Heard: WpContentTypeV1);
delegate_noop!(Heard: WpTearingControlManagerV1);
delegate_noop!(Heard: WpTearingControlV1);
delegate_noop!(Heard: WpAlphaModifierV1);
delegate_noop!(Heard: WpAlphaModifierSurfaceV1);

#[test]
fn pictures_that_follow_a_beat_are_shown_one_a_beat() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let fifo = program
        .global::<WpFifoManagerV1>()
        .get_fifo(&pane.surface, &program.handle, ());

    for side in [11, 12, 13] {
        fifo.set_barrier();
        fifo.wait_barrier();
        program.show(&pane, side, side);
    }

    desk.talk(&mut program);

    assert_eq!(desk.sizes(), [(11, 11)]);

    desk.shell.let_through_what_is_drawn();

    assert_eq!(desk.sizes(), [(11, 11)]);

    for side in [12, 13] {
        desk.shell.due_on("DP-1");
        desk.shell.let_through_what_is_drawn();

        assert_eq!(desk.sizes(), [(side, side)]);
    }

    assert_eq!(desk.shell.has_to_look_at(), None);
}

#[test]
fn a_beat_that_never_comes_is_not_waited_for_forever() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let fifo = program
        .global::<WpFifoManagerV1>()
        .get_fifo(&pane.surface, &program.handle, ());

    fifo.set_barrier();
    program.show(&pane, 11, 11);
    fifo.wait_barrier();
    program.show(&pane, 12, 12);
    desk.talk(&mut program);

    assert_eq!(desk.sizes(), [(11, 11)]);

    let again = desk.shell.has_to_look_at().unwrap();

    desk.shell.time_is(again);
    desk.shell.let_through_what_is_drawn();

    assert_eq!(desk.sizes(), [(12, 12)]);
}

#[test]
fn a_fence_that_is_reached_is_waited_for_no_longer_though_its_picture_waits() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let surface = desk.shell.placed()[0].surface;
    let fifo = program
        .global::<WpFifoManagerV1>()
        .get_fifo(&pane.surface, &program.handle, ());

    fifo.set_barrier();
    program.show(&pane, 11, 11);
    fifo.wait_barrier();
    program.show(&pane, 12, 12);
    desk.talk(&mut program);

    let [(reached, mut draws), (unreached, _still_draws)] =
        [(); 2].map(|()| UnixStream::pair().unwrap());

    draws.write_all(b"drawn").unwrap();

    let held = desk.shell.surfaces.get_mut(&surface).unwrap();

    held.queued
        .front_mut()
        .unwrap()
        .fences
        .extend([reached, unreached].map(|fence| Fence(fence.into())));

    desk.shell.let_through_what_is_drawn();

    assert_eq!(desk.sizes(), [(11, 11)]);
    assert_eq!(desk.shell.fences().count(), 1);
}

#[test]
fn a_picture_with_a_time_is_shown_by_the_first_beat_that_is_not_before_it() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let timer =
        program
            .global::<WpCommitTimingManagerV1>()
            .get_timer(&pane.surface, &program.handle, ());
    let beat = |desk: &mut Desk, now, shown| {
        desk.shell.time_is(ms(now));
        desk.shell.beats_on(
            "DP-1",
            Beat {
                shown: ms(shown),
                period: ms(10),
                varies: false,
            },
        );
        desk.shell.let_through_what_is_drawn();
        desk.sizes()
    };

    beat(&mut desk, 1000, 1010);
    timer.set_timestamp(0, 1, 44_000_000);
    program.show(&pane, 20, 20);
    desk.talk(&mut program);

    assert_eq!(desk.sizes(), [(10, 10)]);
    assert_eq!(desk.shell.has_to_look_at(), Some(ms(1024)));

    assert_eq!(beat(&mut desk, 1024, 1030), [(10, 10)]);
    assert_eq!(desk.shell.has_to_look_at(), Some(ms(1030)));
    assert_eq!(beat(&mut desk, 1031, 1040), [(10, 10)]);
    assert_eq!(beat(&mut desk, 1041, 1050), [(20, 20)]);
    assert_eq!(desk.shell.has_to_look_at(), None);
}

#[test]
fn with_variable_refresh_a_picture_with_a_time_is_looked_at_again_once_a_frame_would_reach_it() {
    const LEAD: Duration = ms(3);

    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let timer =
        program
            .global::<WpCommitTimingManagerV1>()
            .get_timer(&pane.surface, &program.handle, ());
    let beat = |desk: &mut Desk, now| {
        desk.shell.time_is(now);
        desk.shell.beats_on(
            "DP-1",
            Beat {
                shown: now + LEAD,
                period: ms(10),
                varies: true,
            },
        );
        desk.shell.let_through_what_is_drawn();
        desk.sizes()
    };

    beat(&mut desk, ms(1000));
    timer.set_timestamp(0, 2, 0);
    program.show(&pane, 20, 20);
    desk.talk(&mut program);

    assert_eq!(desk.shell.has_to_look_at(), Some(ms(1997)));
    assert_eq!(beat(&mut desk, ms(1996)), [(10, 10)]);
    assert_eq!(desk.shell.has_to_look_at(), Some(ms(1997)));
    assert_eq!(
        beat(&mut desk, ms(1997) - Duration::from_micros(400)),
        [(20, 20)]
    );
}

#[test]
fn a_time_is_said_once_and_is_one() {
    for (times, nanos) in [(2, 0), (1, 1_000_000_000)] {
        let mut desk = Desk::new();

        let mut program = desk.enter();

        let surface = program.surface();
        let timer =
            program
                .global::<WpCommitTimingManagerV1>()
                .get_timer(&surface, &program.handle, ());

        for _ in 0..times {
            timer.set_timestamp(0, 1, nanos);
        }

        assert!(!desk.is_heard_by(&mut program));
        assert_eq!(
            program.fault().map(|(interface, _)| interface),
            Some(WpCommitTimerV1::interface().name.to_owned())
        );
    }
}

#[test]
fn what_a_surface_shows_and_how_clear_it_is_come_with_its_picture() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let content = program
        .global::<WpContentTypeManagerV1>()
        .get_surface_content_type(&pane.surface, &program.handle, ());
    let clearness =
        program
            .global::<WpAlphaModifierV1>()
            .get_surface(&pane.surface, &program.handle, ());

    content.set_content_type(Type::Game);
    clearness.set_multiplier(u32::MAX / 2);
    desk.talk(&mut program);

    assert!((desk.shell.placed()[0].opacity - 1.0).abs() < f32::EPSILON);

    pane.surface.commit();
    desk.talk(&mut program);

    assert!((desk.shell.placed()[0].opacity - 0.5).abs() < 0.001);

    clearness.destroy();
    pane.surface.commit();
    desk.talk(&mut program);

    assert!((desk.shell.placed()[0].opacity - 1.0).abs() < f32::EPSILON);
}

#[test]
fn a_surface_is_in_haste_from_the_picture_that_says_so_until_it_takes_that_back() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let pane = program.opened(&mut desk, 10, 10);
    let surface = desk.shell.placed()[0].surface;
    let tearing = program
        .global::<WpTearingControlManagerV1>()
        .get_tearing_control(&pane.surface, &program.handle, ());

    tearing.set_presentation_hint(PresentationHint::Async);
    desk.talk(&mut program);

    assert_eq!(desk.shell.haste_of(surface), Haste::AtTheBeat);

    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(desk.shell.haste_of(surface), Haste::AtOnce);

    tearing.destroy();
    pane.surface.commit();
    desk.talk(&mut program);

    assert_eq!(desk.shell.haste_of(surface), Haste::AtTheBeat);
}

#[test]
fn a_surface_is_paced_by_one_object_alone() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let surface = program.surface();
    let fifos: WpFifoManagerV1 = program.global();

    for _ in 0..2 {
        fifos.get_fifo(&surface, &program.handle, ());
    }

    assert!(!desk.is_heard_by(&mut program));
    assert_eq!(
        program.fault(),
        Some((WpFifoManagerV1::interface().name.to_owned(), 0))
    );
}
