use std::time::Duration;

use vde_protocol::client::vde_shell_v1::VdeShellV1;
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop, protocol::wl_output::WlOutput,
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
        ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
    },
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
        ext_image_capture_source_v1::ExtImageCaptureSourceV1,
        ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
};

use super::{Desk, Heard, PLAIN, Program, screen, watcher::watching};
use crate::shell::Subject;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Taken {
    Size(u32, u32),
    Drawable(u32, usize),
    AllIsSaid,
    Stopped,
    Ready,
    Failed,
    Offered(u32, u32, u32),
    Window(String),
    Closed,
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;

        heard.taken.extend(match event {
            Event::BufferSize { width, height } => Some(Taken::Size(width, height)),

            Event::DmabufFormat { format, modifiers } => {
                Some(Taken::Drawable(format, modifiers.len() / 8))
            }

            Event::Done => Some(Taken::AllIsSaid),
            Event::Stopped => Some(Taken::Stopped),
            _ => None,
        });
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        heard.taken.extend(match event {
            ext_image_copy_capture_frame_v1::Event::Ready => Some(Taken::Ready),
            ext_image_copy_capture_frame_v1::Event::Failed { .. } => Some(Taken::Failed),
            _ => None,
        });
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_screencopy_frame_v1::Event;

        heard.taken.extend(match event {
            Event::Buffer {
                width,
                height,
                stride,
                ..
            } => Some(Taken::Offered(width, height, stride)),
            Event::Ready { .. } => Some(Taken::Ready),
            Event::Failed => Some(Taken::Failed),
            _ => None,
        });
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } => {
                heard.listed.push(toplevel);
            }

            ext_foreign_toplevel_list_v1::Event::Finished => heard.over.push("windows"),
            _ => {}
        }
    }

    wayland_client::event_created_child!(Self, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_foreign_toplevel_handle_v1::Event::Title { title } => {
                heard.taken.push(Taken::Window(title));
            }

            ext_foreign_toplevel_handle_v1::Event::Closed => heard.taken.push(Taken::Closed),
            _ => {}
        }
    }
}

delegate_noop!(Heard: ExtImageCopyCaptureManagerV1);
delegate_noop!(Heard: ExtImageCaptureSourceV1);
delegate_noop!(Heard: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(Heard: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(Heard: ZwlrScreencopyManagerV1);

impl Program {
    pub fn session(&self, source: &ExtImageCaptureSourceV1) -> ExtImageCopyCaptureSessionV1 {
        self.global::<ExtImageCopyCaptureManagerV1>()
            .create_session(source, Options::empty(), &self.handle, ())
    }

    pub fn session_of_the_screen(&self) -> ExtImageCopyCaptureSessionV1 {
        let source = self
            .global::<ExtOutputImageCaptureSourceManagerV1>()
            .create_source(&self.global::<WlOutput>(), &self.handle, ());

        self.session(&source)
    }

    pub fn capture(
        &self,
        session: &ExtImageCopyCaptureSessionV1,
        (width, height): (i32, i32),
    ) -> ExtImageCopyCaptureFrameV1 {
        let frame = session.create_frame(&self.handle, ());

        frame.attach_buffer(&self.buffer(width, height));
        frame.capture();
        frame
    }
}

pub fn take_what_is_due(desk: &mut Desk) -> usize {
    let due = desk.shell.captures_due("DP-1");
    let count = due.len();

    for capture in due {
        capture.was_taken(Duration::from_secs(1), None);
    }

    count
}

#[test]
fn a_screen_is_captured_at_once_and_then_only_when_it_changed() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    desk.shell.captures_with(Some(7), vec![PLAIN; 2]);

    let session = program.session_of_the_screen();

    desk.talk(&mut program);

    assert_eq!(
        program.heard.taken,
        [
            Taken::Size(1000, 800),
            Taken::Drawable(PLAIN.format, 2),
            Taken::AllIsSaid
        ]
    );

    desk.shell.was_stale(Duration::ZERO);

    let frame = program.capture(&session, (1000, 800));

    desk.talk(&mut program);

    assert_eq!(take_what_is_due(&mut desk), 1);

    desk.talk(&mut program);

    assert_eq!(program.heard.taken.last(), Some(&Taken::Ready));

    frame.destroy();

    let _next = program.capture(&session, (1000, 800));

    desk.talk(&mut program);
    desk.shell.was_stale(Duration::ZERO);

    assert_eq!(take_what_is_due(&mut desk), 0);

    let _pane = program.opened(&mut desk, 100, 100);

    desk.shell.was_stale(Duration::ZERO);

    assert_eq!(take_what_is_due(&mut desk), 1);
}

#[test]
fn a_buffer_of_another_size_is_refused_and_a_session_ends_with_its_screen() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let session = program.session_of_the_screen();
    let _frame = program.capture(&session, (10, 10));

    desk.talk(&mut program);

    assert_eq!(take_what_is_due(&mut desk), 0);

    desk.talk(&mut program);

    assert_eq!(program.heard.taken.last(), Some(&Taken::Failed));

    desk.shell.show_on(vec![screen("OTHER", 1.0)]);
    desk.shell.was_stale(Duration::ZERO);
    desk.talk(&mut program);

    assert_eq!(program.heard.taken.last(), Some(&Taken::Stopped));
}

#[test]
fn the_first_picture_shows_what_is_there_at_rest_and_a_film_goes_on_as_it_moves() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    program.opened(&mut desk, 400, 300);

    let mut filming = desk.enter();

    let session = filming.session_of_the_screen();

    desk.talk(&mut filming);

    for subject in [Subject::AllAtRest, Subject::AllAsItMoves] {
        let frame = filming.capture(&session, (1000, 800));

        desk.talk(&mut filming);
        program.opened(&mut desk, 200, 200);
        desk.shell.was_stale(Duration::ZERO);

        let due = desk.shell.captures_due("DP-1");

        assert_eq!(due.len(), 1);
        assert_eq!(due[0].view.subject, subject);

        for capture in due {
            capture.was_taken(Duration::from_secs(1), None);
        }

        frame.destroy();
        desk.talk(&mut filming);
    }
}

#[test]
fn a_window_is_listed_and_captured_alone_wherever_it_lies() {
    let mut desk = Desk::new();

    let mut program = desk.enter();
    let mut other = desk.enter();
    let pane = program.opened(&mut desk, 300, 200);

    pane.toplevel.set_title("Notes".to_owned());
    desk.talk(&mut program);

    let _list: ExtForeignToplevelListV1 = other.global();

    desk.talk(&mut other);

    assert_eq!(other.heard.taken, [Taken::Window("Notes".to_owned())]);

    let source = other
        .global::<ExtForeignToplevelImageCaptureSourceManagerV1>()
        .create_source(&other.heard.listed[0], &other.handle, ());
    let session = other.session(&source);
    let _frame = other.capture(&session, (300, 200));

    desk.talk(&mut other);

    assert!(other.heard.taken.contains(&Taken::Size(300, 200)));

    let due = desk.shell.captures_due("DP-1");

    assert_eq!(due.len(), 1);
    assert_eq!(desk.shell.placed_of(due[0].view.subject).len(), 1);
}

#[test]
fn an_older_program_captures_a_part_of_the_screen() {
    let mut desk = Desk::new();

    let mut program = desk.enter();

    let manager: ZwlrScreencopyManagerV1 = program.global();
    let frame = manager.capture_output_region(
        0,
        &program.global::<WlOutput>(),
        900,
        700,
        300,
        50,
        &program.handle,
        (),
    );

    desk.talk(&mut program);

    assert_eq!(program.heard.taken, [Taken::Offered(100, 50, 400)]);

    frame.copy(&program.buffer(100, 50));
    desk.talk(&mut program);

    assert_eq!(take_what_is_due(&mut desk), 1);

    desk.talk(&mut program);

    assert_eq!(program.heard.taken.last(), Some(&Taken::Ready));

    let again = manager.capture_output(0, &program.global::<WlOutput>(), &program.handle, ());

    again.copy_with_damage(&program.buffer(1000, 800));
    desk.talk(&mut program);

    assert_eq!(take_what_is_due(&mut desk), 0);
}

#[test]
fn a_film_is_told_of_once_it_is_more_than_a_picture_and_ends_when_it_is_stopped() {
    let mut desk = Desk::new();

    let mut program = desk.enter();
    let mut panel = watching(&mut desk);
    let session = program.session_of_the_screen();
    let mut pictures = 0;

    desk.talk(&mut program);

    while desk.shell.captures.films == 0 && pictures < 10 {
        let _pane = program.opened(&mut desk, 100, 100);
        let frame = program.capture(&session, (1000, 800));

        desk.talk(&mut program);
        desk.shell.was_stale(Duration::ZERO);
        pictures += take_what_is_due(&mut desk);
        desk.shell.time_is(Duration::from_secs(1));
        desk.talk(&mut program);
        frame.destroy();
    }

    assert_eq!((desk.shell.captures.films, pictures), (1, 3));

    panel.global::<VdeShellV1>().stop_films();
    desk.talk(&mut panel);
    desk.talk(&mut program);

    assert_eq!(desk.shell.captures.films, 0);
    assert_eq!(program.heard.taken.last(), Some(&Taken::Stopped));
}
