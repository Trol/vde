use std::fs::File;

use vde_core::Size;
use vde_stream::Pixel;

use super::in_memory;

#[test]
fn shared_memory_is_as_long_as_the_bytes_of_its_pixels_ask_for() {
    let size = Size {
        width: 1921,
        height: 1081,
    };

    for (pixel, stride) in [
        (Pixel::Bgrx, 7684),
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
