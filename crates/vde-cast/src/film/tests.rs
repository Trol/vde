use std::fs::File;

use vde_core::{DmaBuf, Size};
use vde_stream::Pixel;
use vde_wayland::Depth;

use super::{in_memory, labelled, lent_in, looks};

#[test]
fn shared_memory_is_as_long_as_the_bytes_of_its_pixels_ask_for() {
    let size = Size {
        width: 1921,
        height: 1081,
    };

    for (pixel, stride) in [
        (Pixel::Bgrx, 7684),
        (Pixel::Bgra, 7684),
        (Pixel::Xrgb210, 7684),
        (Pixel::RgbaF16, 15_368),
    ] {
        let memory = in_memory(size, pixel).unwrap();

        assert_eq!(
            (memory.offset, memory.stride, memory.length),
            (0, stride, stride * 1081)
        );
        assert_eq!(
            File::from(memory.fd).metadata().unwrap().len(),
            u64::from(stride * 1081)
        );
    }
}

#[test]
fn memory_of_the_gpu_is_said_to_have_alpha_only_where_the_picture_has_it() {
    let lent = || DmaBuf {
        memory: File::open("/dev/null").unwrap().into(),
        memory_of_colour: None,
        size: Size {
            width: 8,
            height: 8,
        },
        format: DmaBuf::XRGB8888,
        modifier: DmaBuf::LINEAR,
        planes: Vec::new(),
    };

    assert_eq!(labelled(lent(), Pixel::Bgra).format, DmaBuf::ARGB8888);
    assert_eq!(labelled(lent(), Pixel::Bgrx).format, DmaBuf::XRGB8888);
    assert_eq!(lent_in(looks::depth_of(Pixel::Bgra)), lent_in(Depth::Eight));
}
