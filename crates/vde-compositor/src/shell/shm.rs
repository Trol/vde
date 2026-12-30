use std::{
    fs::File,
    io,
    os::{fd::OwnedFd, unix::fs::FileExt},
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    },
};

use rustix::fs::{MemfdFlags, memfd_create};
use vde_core::Size;
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    protocol::{
        wl_shm::{self, Format, WlShm},
        wl_shm_pool::{self, WlShmPool},
    },
};

use super::{
    Shell, buffer,
    offering::Audience,
    tally::{Counted, Counts},
};

const BYTES_OF_A_PIXEL: i64 = 4;

#[derive(Debug)]
struct Memory {
    file: File,
    _counted: Option<Counted>,
}

pub struct Pool {
    memory: Arc<Memory>,
    length: AtomicI32,
}

#[derive(Clone, Debug)]
pub struct Buffer {
    memory: Arc<Memory>,
    offset: u64,
    pub size: Size,
    pub stride: u32,
    pub has_alpha: bool,
}

impl Buffer {
    fn within(pool: &Pool, offset: i32, size: Size, stride: i32, has_alpha: bool) -> Option<Self> {
        let is_whole = offset >= 0 && size.width > 0 && size.height > 0;
        let row = i64::from(size.width) * BYTES_OF_A_PIXEL;
        let end = i64::from(offset) + i64::from(stride) * i64::from(size.height);

        let fits = i64::from(stride) >= row
            && i64::from(stride) % BYTES_OF_A_PIXEL == 0
            && end <= i64::from(pool.length.load(Ordering::Relaxed));

        (is_whole && fits).then_some(Self {
            memory: Arc::clone(&pool.memory),
            offset: u64::try_from(offset).ok()?,
            size,
            stride: u32::try_from(stride).ok()?,
            has_alpha,
        })
    }

    pub fn of_one(pixel: [u8; 4]) -> io::Result<Self> {
        let memory = File::from(memfd_create("pixel", MemfdFlags::CLOEXEC)?);

        memory.write_all_at(&pixel, 0)?;

        Ok(Self {
            memory: Arc::new(Memory {
                file: memory,
                _counted: None,
            }),
            offset: 0,
            size: Size {
                width: 1,
                height: 1,
            },
            stride: BYTES_OF_A_PIXEL as u32,
            has_alpha: true,
        })
    }

    pub fn write(&self, rows: &[u8]) -> io::Result<()> {
        let row = self.size.width.unsigned_abs() as usize * BYTES_OF_A_PIXEL as usize;

        if self.stride as usize == row {
            return self.memory.file.write_all_at(rows, self.offset);
        }

        for (at, pixels) in rows.chunks_exact(row).enumerate() {
            let start = self.offset + at as u64 * u64::from(self.stride);

            self.memory.file.write_all_at(pixels, start)?;
        }

        Ok(())
    }

    pub fn read(&self, from_row: u32, into: &mut [u8]) -> io::Result<()> {
        let row = u64::from(from_row) * u64::from(self.stride);

        self.memory.file.read_exact_at(into, self.offset + row)
    }
}

impl GlobalDispatch<WlShm, Audience> for Shell {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlShm>,
        _: &Audience,
        data: &mut DataInit<'_, Self>,
    ) {
        let shm = data.init(new, ());

        shm.format(Format::Argb8888);
        shm.format(Format::Xrgb8888);
    }

    fn can_view(client: Client, audience: &Audience) -> bool {
        audience.holds(&client)
    }
}

impl Dispatch<WlShm, ()> for Shell {
    fn request(
        shell: &mut Self,
        _: &Client,
        shm: &WlShm,
        request: wl_shm::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, size } = request {
            let memory: OwnedFd = fd;

            data.init(
                id,
                Pool {
                    memory: Arc::new(Memory {
                        file: memory.into(),
                        _counted: shell.count(shm, Counts::Files),
                    }),
                    length: AtomicI32::new(size),
                },
            );

            if size <= 0 {
                shm.post_error(wl_shm::Error::InvalidStride, "a pool is not empty");
            }
        }
    }
}

impl Dispatch<WlShmPool, Pool> for Shell {
    fn request(
        _: &mut Self,
        _: &Client,
        raw: &WlShmPool,
        request: wl_shm_pool::Request,
        pool: &Pool,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer {
                id,
                offset,
                width,
                height,
                stride,
                format,
            } => {
                let has_alpha = match format {
                    WEnum::Value(Format::Argb8888) => Some(true),
                    WEnum::Value(Format::Xrgb8888) => Some(false),
                    _ => None,
                };
                let made = has_alpha.and_then(|has_alpha| {
                    Buffer::within(pool, offset, Size { width, height }, stride, has_alpha)
                });

                if has_alpha.is_none() {
                    raw.post_error(wl_shm::Error::InvalidFormat, "the format was not offered");
                } else if made.is_none() {
                    raw.post_error(wl_shm::Error::InvalidStride, "the buffer leaves its pool");
                }

                data.init(id, made.map(buffer::Buffer::Written));
            }

            wl_shm_pool::Request::Resize { size } => {
                let before = pool.length.fetch_max(size, Ordering::Relaxed);

                if size < before {
                    raw.post_error(wl_shm::Error::InvalidFd, "a pool only grows");
                }
            }

            _ => {}
        }
    }
}
