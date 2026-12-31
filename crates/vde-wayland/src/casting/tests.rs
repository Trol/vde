use std::{
    fs::File,
    os::{
        fd::{AsFd, OwnedFd},
        unix::{fs::FileExt, net::UnixStream},
    },
    sync::Arc,
    thread,
};

use parking_lot::Mutex;
use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::{MemfdFlags, memfd_create},
};
use vde_core::{Rect, Size};
use vde_protocol::server::{
    vde_film_colour_v1::{self, Curve, Primaries, VdeFilmColourV1},
    vde_film_colours_v1::{self, VdeFilmColoursV1},
};
use wayland_protocols::ext::{
    image_capture_source::v1::server::{
        ext_image_capture_source_v1::{self, ExtImageCaptureSourceV1},
        ext_output_image_capture_source_manager_v1::{self, ExtOutputImageCaptureSourceManagerV1},
    },
    image_copy_capture::v1::server::{
        ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
        ext_image_copy_capture_manager_v1::{self, ExtImageCopyCaptureManagerV1},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    backend::{ClientData, ClientId, DisconnectReason},
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_output::{self, WlOutput},
        wl_shm::{self, Format as ServerFormat, WlShm},
        wl_shm_pool::{self, WlShmPool},
    },
};

use super::{Cast, CastNews, Depth, Gamut, Light, ToCast, Writing};

const SIZE: Size = Size {
    width: 8,
    height: 4,
};

struct Guest;

impl ClientData for Guest {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Colours,
    Set(Curve, Primaries, u32, u32),
    Sheet(ServerFormat, i32),
}

struct Server {
    asked: Arc<Mutex<Vec<Asked>>>,
    frame: Option<WlBuffer>,
    taken: i32,
}

struct Pool {
    memory: OwnedFd,
}

struct Lent {
    memory: File,
    length: usize,
}

fn told_of_the_session(session: &ExtImageCopyCaptureSessionV1, has_floats: bool) {
    session.buffer_size(SIZE.width as u32, SIZE.height as u32);
    session.shm_format(ServerFormat::Xrgb8888);
    session.shm_format(ServerFormat::Argb8888);
    session.shm_format(ServerFormat::Xrgb2101010);

    if has_floats {
        session.shm_format(ServerFormat::Xbgr16161616f);
    }

    session.done();
}

impl GlobalDispatch<WlOutput, ()> for Server {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlOutput>,
        (): &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let output = data.init(new, ());

        output.name("DP-1".to_owned());
        output.done();
    }
}

macro_rules! global {
    ($($interface:ty),*) => {
        $(
            impl GlobalDispatch<$interface, ()> for Server {
                fn bind(
                    _: &mut Self,
                    _: &DisplayHandle,
                    _: &Client,
                    new: New<$interface>,
                    (): &(),
                    data: &mut DataInit<'_, Self>,
                ) {
                    data.init(new, ());
                }
            }
        )*
    };
}

global!(
    ExtOutputImageCaptureSourceManagerV1,
    ExtImageCopyCaptureManagerV1,
    VdeFilmColoursV1,
    WlShm
);

impl Dispatch<WlOutput, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: wl_output::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<ExtOutputImageCaptureSourceManagerV1, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtOutputImageCaptureSourceManagerV1,
        request: ext_output_image_capture_source_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let ext_output_image_capture_source_manager_v1::Request::CreateSource {
            source, ..
        } = request
        {
            data.init(source, ());
        }
    }
}

impl Dispatch<ExtImageCaptureSourceV1, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtImageCaptureSourceV1,
        _: ext_image_capture_source_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<ExtImageCopyCaptureManagerV1, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtImageCopyCaptureManagerV1,
        request: ext_image_copy_capture_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let ext_image_copy_capture_manager_v1::Request::CreateSession { session, .. } = request {
            told_of_the_session(&data.init(session, ()), false);
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ExtImageCopyCaptureSessionV1,
        request: ext_image_copy_capture_session_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let ext_image_copy_capture_session_v1::Request::CreateFrame { frame } = request {
            data.init(frame, ());
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for Server {
    fn request(
        server: &mut Self,
        _: &Client,
        raw: &ExtImageCopyCaptureFrameV1,
        request: ext_image_copy_capture_frame_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use ext_image_copy_capture_frame_v1::Request;

        match request {
            Request::AttachBuffer { buffer } => server.frame = Some(buffer),

            Request::Capture => {
                let buffer = server.frame.take().unwrap();
                let lent = buffer.data::<Lent>().unwrap();
                let bytes: Vec<u8> = (0..lent.length).map(|at| (at % 251) as u8).collect();

                lent.memory.write_all_at(&bytes, 0).unwrap();
                server.taken += 1;

                for at in 0..server.taken {
                    raw.damage(at, at, 2, 1);
                }

                raw.ready();
            }

            _ => {}
        }
    }
}

impl Dispatch<WlShm, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlShm,
        request: wl_shm::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, .. } = request {
            data.init(id, Pool { memory: fd });
        }
    }
}

impl Dispatch<WlShmPool, Pool> for Server {
    fn request(
        server: &mut Self,
        _: &Client,
        _: &WlShmPool,
        request: wl_shm_pool::Request,
        pool: &Pool,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm_pool::Request::CreateBuffer {
            id,
            height,
            stride,
            format: WEnum::Value(format),
            ..
        } = request
        {
            server.asked.lock().push(Asked::Sheet(format, stride));
            data.init(
                id,
                Lent {
                    memory: File::from(pool.memory.try_clone().unwrap()),
                    length: (stride * height) as usize,
                },
            );
        }
    }
}

impl Dispatch<WlBuffer, Lent> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlBuffer,
        _: wl_buffer::Request,
        _: &Lent,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<VdeFilmColoursV1, ()> for Server {
    fn request(
        server: &mut Self,
        _: &Client,
        _: &VdeFilmColoursV1,
        request: vde_film_colours_v1::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let vde_film_colours_v1::Request::GetColours { id, session } = request {
            let colour = data.init(id, ());

            server.asked.lock().push(Asked::Colours);
            colour.light(1, 203, 50, 1000);
            colour.primaries(
                680_000, 320_000, 265_000, 690_000, 150_000, 60_000, 312_700, 329_000,
            );
            colour.done();
            told_of_the_session(&session, true);
        }
    }
}

impl Dispatch<VdeFilmColourV1, ()> for Server {
    fn request(
        server: &mut Self,
        _: &Client,
        _: &VdeFilmColourV1,
        request: vde_film_colour_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let vde_film_colour_v1::Request::Set {
            curve: WEnum::Value(curve),
            primaries: WEnum::Value(primaries),
            white_nits,
            brightest_nits,
        } = request
        {
            server
                .asked
                .lock()
                .push(Asked::Set(curve, primaries, white_nits, brightest_nits));
        }
    }
}

fn served(offers_colours: bool) -> (Cast, Arc<Mutex<Vec<Asked>>>) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut server = Server {
        asked: Arc::clone(&asked),
        frame: None,
        taken: 0,
    };

    thread::spawn(move || {
        let mut display = Display::<Server>::new().unwrap();

        let mut handle = display.handle();

        handle.create_global::<Server, WlOutput, _>(4, ());
        handle.create_global::<Server, ExtOutputImageCaptureSourceManagerV1, _>(1, ());
        handle.create_global::<Server, ExtImageCopyCaptureManagerV1, _>(1, ());
        handle.create_global::<Server, WlShm, _>(1, ());

        if offers_colours {
            handle.create_global::<Server, VdeFilmColoursV1, _>(1, ());
        }

        handle.insert_client(theirs, Arc::new(Guest)).unwrap();

        loop {
            let backend = display.backend();
            let mut watched = [PollFd::from_borrowed_fd(backend.poll_fd(), PollFlags::IN)];

            if poll(&mut watched, None).is_err()
                || display.dispatch_clients(&mut server).is_err()
                || display.flush_clients().is_err()
            {
                return;
            }
        }
    });

    let connection = wayland_client::Connection::from_socket(ours).unwrap();
    let cast = Cast::over(&connection, &ToCast::Screen("DP-1".to_owned()), false)
        .unwrap()
        .unwrap();

    (cast, asked)
}

fn heard_until(cast: &mut Cast, is_so: impl Fn(&CastNews) -> bool) {
    loop {
        cast.queue.hear(&mut cast.heard).unwrap();

        if cast.heard.news.iter().any(&is_so) {
            return;
        }
    }
}

#[test]
fn the_light_is_heard_and_half_floats_are_offered_once_asked_for() {
    let (mut cast, _) = served(true);

    assert_eq!(cast.light(), None);
    assert!(!cast.is_written_in_memory(Depth::Half));

    cast.hears_of_the_light().unwrap();

    assert_eq!(
        cast.light(),
        Some(Light {
            is_hdr: true,
            white_nits: 203,
            brightest_nits: 1000,
            red: (680_000, 320_000),
            green: (265_000, 690_000),
            blue: (150_000, 60_000),
        })
    );
    assert!(
        [Depth::Eight, Depth::Ten, Depth::Half]
            .into_iter()
            .all(|depth| cast.is_written_in_memory(depth))
    );
}

#[test]
fn a_session_made_anew_is_told_the_colours_it_had_before_it_is_asked_for_pictures() {
    let (mut cast, asked) = served(true);

    cast.hears_of_the_light().unwrap();
    cast.writes(Writing::Pq {
        white_nits: 203,
        brightest_nits: 1000,
    })
    .unwrap();
    cast.heard.news.clear();

    assert!(!cast.awaits_the_light());

    cast.begin_anew();

    assert!(cast.awaits_the_light());

    heard_until(&mut cast, |news| matches!(news, CastNews::Sized(_)));

    assert!(!cast.awaits_the_light());

    let pq = || Asked::Set(Curve::Pq, Primaries::Bt2020, 203, 1000);

    assert_eq!(*asked.lock(), [Asked::Colours, pq(), Asked::Colours, pq()]);
}

#[test]
fn colours_without_light_of_their_own_are_set_without_nits() {
    let (mut cast, asked) = served(true);

    cast.hears_of_the_light().unwrap();
    cast.writes(Writing::Linear(Gamut::Bt2020)).unwrap();
    cast.writes(Writing::Srgb(Gamut::DisplayP3)).unwrap();
    cast.writes(Writing::Srgb(Gamut::Bt709)).unwrap();
    cast.queue.catch_up(&mut cast.heard).unwrap();

    assert_eq!(
        asked.lock()[1..],
        [
            Asked::Set(Curve::Linear, Primaries::Bt2020, 0, 0),
            Asked::Set(Curve::Srgb, Primaries::DisplayP3, 0, 0),
            Asked::Set(Curve::Srgb, Primaries::Bt709, 0, 0),
        ]
    );
}

#[test]
fn a_compositor_that_offers_no_colours_is_filmed_as_ever() {
    let (mut cast, asked) = served(false);

    cast.hears_of_the_light().unwrap();
    cast.writes(Writing::Linear(Gamut::Bt2020)).unwrap();
    cast.queue.catch_up(&mut cast.heard).unwrap();

    assert_eq!(cast.light(), None);
    assert!(cast.is_written_in_memory(Depth::Eight));
    assert!(!cast.is_written_in_memory(Depth::Half));
    assert!(asked.lock().is_empty());
}

#[test]
fn pictures_of_eight_bytes_a_pixel_are_written_into_memory_of_that_size() {
    let (mut cast, asked) = served(true);

    cast.hears_of_the_light().unwrap();
    cast.heard.news.clear();

    let stride = SIZE.width * 8;
    let length = (stride * SIZE.height) as usize;
    let memory = File::from(memfd_create("picture", MemfdFlags::CLOEXEC).unwrap());

    memory.set_len(length as u64).unwrap();

    let sheet = cast.sheet(memory.as_fd(), SIZE, stride, Depth::Half);

    cast.take(&sheet).unwrap();
    heard_until(&mut cast, |news| matches!(news, CastNews::Taken { .. }));

    let mut bytes = vec![0; length];

    memory.read_exact_at(&mut bytes, 0).unwrap();

    assert_eq!(
        asked.lock().last(),
        Some(&Asked::Sheet(ServerFormat::Xbgr16161616f, 64))
    );
    assert_eq!(
        bytes,
        (0..length).map(|at| (at % 251) as u8).collect::<Vec<_>>()
    );
}

#[test]
fn what_changed_in_each_picture_taken_is_told_anew() {
    let (mut cast, _) = served(false);

    cast.heard.news.clear();

    assert!(cast.changed().is_empty());

    let memory = File::from(memfd_create("picture", MemfdFlags::CLOEXEC).unwrap());

    memory
        .set_len((SIZE.width * 4 * SIZE.height) as u64)
        .unwrap();

    let sheet = cast.sheet(memory.as_fd(), SIZE, SIZE.width * 4, Depth::Eight);

    for taken in 1..=2 {
        cast.take(&sheet).unwrap();
        heard_until(&mut cast, |news| matches!(news, CastNews::Taken { .. }));
        cast.look().unwrap();

        let areas: Vec<_> = (0..taken).map(|at| Rect::new(at, at, 2, 1)).collect();

        assert_eq!(cast.changed(), areas);
    }
}

#[test]
fn a_picture_one_can_see_through_is_written_into_memory_with_alpha() {
    let (mut cast, asked) = served(true);

    cast.hears_of_the_light().unwrap();

    assert!(cast.is_written_in_memory(Depth::EightSeeThrough));

    let memory = File::from(memfd_create("picture", MemfdFlags::CLOEXEC).unwrap());

    memory
        .set_len((SIZE.width * 4 * SIZE.height) as u64)
        .unwrap();

    let sheet = cast.sheet(memory.as_fd(), SIZE, SIZE.width * 4, Depth::EightSeeThrough);

    cast.take(&sheet).unwrap();
    heard_until(&mut cast, |news| matches!(news, CastNews::Taken { .. }));

    assert_eq!(
        asked.lock().last(),
        Some(&Asked::Sheet(ServerFormat::Argb8888, 32))
    );
}
