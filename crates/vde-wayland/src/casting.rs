use std::{
    fs::File,
    io,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::fs::FileExt,
    },
    time::{Duration, Instant},
};

use rustix::{
    fs::{MemfdFlags, memfd_create},
    time::{ClockId, clock_gettime},
};
use vde_core::{DmaBuf, Pixels, Size};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    backend::WaylandError,
    delegate_noop, event_created_child,
    protocol::{
        wl_buffer::WlBuffer,
        wl_output::{self, WlOutput},
        wl_registry::{self, WlRegistry},
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
    },
};
use wayland_protocols::{
    ext::{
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
            ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
            ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
            ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
        },
    },
    wp::linux_dmabuf::zv1::client::{
        zwp_linux_buffer_params_v1::{Flags, ZwpLinuxBufferParamsV1},
        zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
    },
};

use crate::{
    Error, Result,
    hearing::{Globals, Offers, Queue},
};

const NAMED_SINCE: u32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToCast {
    Screen(String),
    Window(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowHere {
    pub identifier: String,
    pub title: String,
    pub app_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastNews {
    Sized(Size),
    Taken { shown: Instant },
    Failed,
    Over,
}

#[derive(Debug)]
pub struct Sheet {
    raw: WlBuffer,
    size: Size,
}

#[derive(Debug)]
pub struct Cast {
    queue: Queue<Heard>,
    heard: Heard,
    captures: ExtImageCopyCaptureManagerV1,
    source: ExtImageCaptureSourceV1,
    options: Options,
    session: ExtImageCopyCaptureSessionV1,
    frame: Option<ExtImageCopyCaptureFrameV1>,
    shm: WlShm,
    dmabuf: Option<ZwpLinuxDmabufV1>,
}

#[derive(Debug, Default)]
struct Heard {
    screens: Vec<(WlOutput, String)>,
    windows: Vec<(ExtForeignToplevelHandleV1, WindowHere)>,
    size: Option<Size>,
    modifiers: Vec<u64>,
    device: Option<u64>,
    shown: Option<Duration>,
    news: Vec<CastNews>,
}

impl Drop for Sheet {
    fn drop(&mut self) {
        self.raw.destroy();
    }
}

pub fn windows_here() -> Result<Vec<WindowHere>> {
    let (globals, mut queue) = reached()?;
    let mut heard = Heard::default();

    hear_of_the_windows(&globals, &mut queue, &mut heard)?;
    Ok(heard
        .windows
        .into_iter()
        .map(|(_, window)| window)
        .collect())
}

pub fn picture_of(what: &ToCast) -> Result<Option<Pixels>> {
    let Some(mut cast) = Cast::of(what, false)? else {
        return Ok(None);
    };
    let Some(size) = cast.size() else {
        return Ok(None);
    };
    let waiting = |source: io::Error| Error::Waiting { source };
    let mut pixels = Pixels::clear(size);
    let memory = memfd_create("picture", MemfdFlags::CLOEXEC)
        .map(File::from)
        .map_err(|errno| waiting(errno.into()))?;

    memory.set_len(pixels.bytes.len() as u64).map_err(waiting)?;
    cast.heard.news.clear();

    let sheet = cast.sheet(
        memory.as_fd(),
        size,
        size.width * Pixels::BYTES_OF_ONE as i32,
    );

    cast.take(&sheet)?;

    while cast.heard.news.is_empty() {
        cast.queue.hear(&mut cast.heard).map_err(not_understood)?;
    }

    if !cast
        .heard
        .news
        .iter()
        .any(|news| matches!(news, CastNews::Taken { .. }))
    {
        return Ok(None);
    }

    memory
        .read_exact_at(&mut pixels.bytes, 0)
        .map_err(waiting)?;

    for [.., alpha] in pixels.bytes.as_chunks_mut::<4>().0 {
        *alpha = u8::MAX;
    }

    Ok(Some(pixels))
}

impl Cast {
    pub fn of(what: &ToCast, has_the_pointer: bool) -> Result<Option<Self>> {
        let (globals, mut queue) = reached()?;
        let handle = queue.handle();
        let mut heard = Heard::default();

        let source = match what {
            ToCast::Screen(name) => source_of_a_screen(&globals, &mut queue, &mut heard, name)?,
            ToCast::Window(named) => source_of_a_window(&globals, &mut queue, &mut heard, named)?,
        };
        let Some(source) = source else {
            return Ok(None);
        };
        let captures: ExtImageCopyCaptureManagerV1 = bound(&globals, &handle)?;
        let options = if has_the_pointer {
            Options::PaintCursors
        } else {
            Options::empty()
        };

        let session = captures.create_session(&source, options, &handle, ());
        let mut cast = Self {
            captures,
            source,
            options,
            session,
            frame: None,
            shm: bound(&globals, &handle)?,
            dmabuf: globals.bind(&handle, 3..=3, ()).ok(),
            queue,
            heard,
        };

        while cast.heard.news.is_empty() {
            cast.queue.hear(&mut cast.heard).map_err(not_understood)?;
        }

        Ok(cast.size().is_some().then_some(cast))
    }

    pub fn begin_anew(&mut self) {
        if let Some(frame) = self.frame.take() {
            frame.destroy();
        }

        self.session.destroy();
        self.session =
            self.captures
                .create_session(&self.source, self.options, &self.queue.handle(), ());

        let _ = self.queue.flush();
    }

    pub const fn size(&self) -> Option<Size> {
        self.heard.size
    }

    pub fn modifiers(&self) -> &[u64] {
        if self.dmabuf.is_some() {
            &self.heard.modifiers
        } else {
            &[]
        }
    }

    pub const fn device(&self) -> Option<u64> {
        self.heard.device
    }

    pub fn waits_on(&self) -> BorrowedFd<'_> {
        self.queue.as_fd()
    }

    pub fn look(&mut self) -> Result<Vec<CastNews>> {
        loop {
            self.queue
                .dispatch_pending(&mut self.heard)
                .map_err(not_understood)?;
            self.queue
                .flush()
                .map_err(|source| Error::ConnectionLost { source })?;

            let Some(guard) = self.queue.prepare_read() else {
                continue;
            };

            match guard.read() {
                Ok(_) => {}

                Err(WaylandError::Io(source)) if source.kind() == io::ErrorKind::WouldBlock => {
                    break;
                }

                Err(source) => return Err(Error::ConnectionLost { source }),
            }
        }

        let news = std::mem::take(&mut self.heard.news);

        if news
            .iter()
            .any(|news| matches!(news, CastNews::Taken { .. } | CastNews::Failed))
            && let Some(frame) = self.frame.take()
        {
            frame.destroy();
        }

        Ok(news)
    }

    pub fn sheet_of_the_gpu(&self, memory: &DmaBuf) -> Option<Sheet> {
        let handle = self.queue.handle();
        let params = self.dmabuf.as_ref()?.create_params(&handle, ());

        for (at, plane) in (0..).zip(&memory.planes) {
            params.add(
                memory.memory.as_fd(),
                at,
                plane.offset,
                plane.stride,
                (memory.modifier >> 32) as u32,
                memory.modifier as u32,
            );
        }

        let raw = params.create_immed(
            memory.size.width,
            memory.size.height,
            memory.format,
            Flags::empty(),
            &handle,
            (),
        );

        params.destroy();
        Some(Sheet {
            raw,
            size: memory.size,
        })
    }

    pub fn sheet(&self, memory: BorrowedFd<'_>, size: Size, stride: i32) -> Sheet {
        let handle = self.queue.handle();
        let pool = self
            .shm
            .create_pool(memory, stride.saturating_mul(size.height), &handle, ());

        let raw = pool.create_buffer(
            0,
            size.width,
            size.height,
            stride,
            Format::Xrgb8888,
            &handle,
            (),
        );

        pool.destroy();
        Sheet { raw, size }
    }

    pub const fn is_taking(&self) -> bool {
        self.frame.is_some()
    }

    pub fn take(&mut self, onto: &Sheet) -> Result<()> {
        let frame = self.session.create_frame(&self.queue.handle(), ());

        frame.attach_buffer(&onto.raw);
        frame.damage_buffer(0, 0, onto.size.width, onto.size.height);
        frame.capture();
        self.frame = Some(frame);
        self.queue
            .flush()
            .map_err(|source| Error::ConnectionLost { source })
    }
}

fn at_the_clock(shown: Duration) -> Instant {
    const FARTHEST: Duration = Duration::from_secs(1);

    let instant = Instant::now();
    let now = Duration::try_from(clock_gettime(ClockId::Monotonic)).unwrap_or_default();
    let ago = now.saturating_sub(shown).min(FARTHEST);
    let ahead = shown.saturating_sub(now).min(FARTHEST);

    instant.checked_sub(ago).unwrap_or(instant) + ahead
}

fn reached() -> Result<(Globals, Queue<Heard>)> {
    let connection =
        Connection::connect_to_env().map_err(|source| Error::NoCompositor { source })?;

    Globals::offered(&connection).map_err(|source| Error::NoRegistry { source })
}

fn bound<I: Proxy + 'static>(globals: &Globals, handle: &QueueHandle<Heard>) -> Result<I>
where
    Heard: Dispatch<I, ()>,
{
    globals
        .bind(handle, 1..=1, ())
        .map_err(|_| Error::NotOffered {
            interface: I::interface().name,
        })
}

fn not_understood(source: wayland_client::DispatchError) -> Error {
    Error::NotUnderstood {
        source: Box::new(source),
    }
}

fn source_of_a_screen(
    globals: &Globals,
    queue: &mut Queue<Heard>,
    heard: &mut Heard,
    name: &str,
) -> Result<Option<ExtImageCaptureSourceV1>> {
    let handle = queue.handle();
    let sources: ExtOutputImageCaptureSourceManagerV1 = bound(globals, &handle)?;

    for global in globals.contents().clone_list() {
        if global.interface == WlOutput::interface().name && global.version >= NAMED_SINCE {
            let output = globals
                .registry()
                .bind(global.name, NAMED_SINCE, &handle, ());

            heard.screens.push((output, String::new()));
        }
    }

    queue.catch_up(heard).map_err(not_understood)?;

    let source = heard
        .screens
        .iter()
        .find(|(_, known)| known == name)
        .map(|(output, _)| sources.create_source(output, &handle, ()));

    sources.destroy();
    Ok(source)
}

fn source_of_a_window(
    globals: &Globals,
    queue: &mut Queue<Heard>,
    heard: &mut Heard,
    identifier: &str,
) -> Result<Option<ExtImageCaptureSourceV1>> {
    let handle = queue.handle();
    let sources: ExtForeignToplevelImageCaptureSourceManagerV1 = bound(globals, &handle)?;

    hear_of_the_windows(globals, queue, heard)?;

    let source = heard
        .windows
        .iter()
        .find(|(_, window)| window.identifier == identifier)
        .map(|(window, _)| sources.create_source(window, &handle, ()));

    sources.destroy();
    Ok(source)
}

fn hear_of_the_windows(
    globals: &Globals,
    queue: &mut Queue<Heard>,
    heard: &mut Heard,
) -> Result<()> {
    let list: ExtForeignToplevelListV1 = bound(globals, &queue.handle())?;

    queue.catch_up(heard).map_err(not_understood)?;
    list.stop();
    Ok(())
}

impl Dispatch<WlRegistry, Offers> for Heard {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &Offers,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlOutput, ()> for Heard {
    fn event(
        heard: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            for (known, called) in &mut heard.screens {
                if known == output {
                    called.clone_from(&name);
                }
            }
        }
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
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            heard.windows.push((toplevel, WindowHere::default()));
        }
    }

    event_created_child!(Self, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        raw: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(at) = heard.windows.iter().position(|(known, _)| known == raw) else {
            return;
        };
        let window = &mut heard.windows[at].1;

        match event {
            ext_foreign_toplevel_handle_v1::Event::Title { title } => window.title = title,
            ext_foreign_toplevel_handle_v1::Event::AppId { app_id } => window.app_id = app_id,

            ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } => {
                window.identifier = identifier;
            }

            ext_foreign_toplevel_handle_v1::Event::Closed => {
                heard.windows.remove(at);
            }

            _ => {}
        }
    }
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
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => {
                heard.modifiers.clear();
                heard.size = i32::try_from(width)
                    .ok()
                    .zip(i32::try_from(height).ok())
                    .map(|(width, height)| Size { width, height });
            }

            ext_image_copy_capture_session_v1::Event::DmabufDevice { device } => {
                heard.device = device.try_into().ok().map(u64::from_ne_bytes);
            }

            ext_image_copy_capture_session_v1::Event::DmabufFormat { format, modifiers }
                if format == DmaBuf::XRGB8888 =>
            {
                heard.modifiers = modifiers
                    .as_chunks()
                    .0
                    .iter()
                    .map(|modifier| u64::from_ne_bytes(*modifier))
                    .collect();
            }

            ext_image_copy_capture_session_v1::Event::Done => {
                heard.news.extend(heard.size.map(CastNews::Sized));
            }

            ext_image_copy_capture_session_v1::Event::Stopped => {
                heard.size = None;
                heard.news.push(CastNews::Over);
            }

            _ => {}
        }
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
        match event {
            ext_image_copy_capture_frame_v1::Event::PresentationTime {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
            } => {
                let seconds = u64::from(tv_sec_hi) << 32 | u64::from(tv_sec_lo);

                heard.shown = Some(Duration::new(seconds, tv_nsec));
            }

            ext_image_copy_capture_frame_v1::Event::Ready => {
                let shown = heard.shown.take().map_or_else(Instant::now, at_the_clock);

                heard.news.push(CastNews::Taken { shown });
            }

            ext_image_copy_capture_frame_v1::Event::Failed { reason } => {
                heard.news.push(match reason.into_result() {
                    Ok(FailureReason::Stopped) => CastNews::Over,
                    _ => CastNews::Failed,
                });
            }

            _ => {}
        }
    }
}

delegate_noop!(Heard: ExtImageCaptureSourceV1);
delegate_noop!(Heard: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(Heard: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(Heard: ExtImageCopyCaptureManagerV1);
delegate_noop!(Heard: ignore ZwpLinuxDmabufV1);
delegate_noop!(Heard: ignore ZwpLinuxBufferParamsV1);
delegate_noop!(Heard: ignore WlShm);
delegate_noop!(Heard: WlShmPool);
delegate_noop!(Heard: ignore WlBuffer);
