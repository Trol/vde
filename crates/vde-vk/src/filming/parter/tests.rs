mod drawn {
    use std::slice;

    use ash::vk;
    use vde_core::{Rect, Size};

    use super::super::{PLANES, Parter};
    use crate::{
        Depth, Device, Instance, Pipelines, Texture,
        device::extent_of,
        filming::part_of,
        memory::{For, Mapped, described},
    };

    const SCREEN: Size = Size {
        width: 24,
        height: 10,
    };
    const FILM: vk::Extent2D = vk::Extent2D {
        width: 16,
        height: 8,
    };

    const LIGHT_OF_A_PART: [u8; 128] = [
        128, 119, 64, 67, 91, 182, 63, 68, 172, 115, 183, 85, 193, 176, 122, 119, 144, 152, 161,
        48, 179, 161, 110, 51, 167, 113, 105, 186, 208, 76, 89, 74, 61, 116, 155, 53, 124, 110,
        195, 103, 163, 158, 174, 175, 126, 128, 134, 65, 128, 140, 66, 114, 53, 188, 110, 177, 90,
        103, 134, 117, 60, 124, 164, 131, 67, 151, 178, 113, 81, 54, 134, 163, 166, 177, 101, 139,
        95, 126, 109, 88, 80, 163, 128, 214, 74, 164, 110, 69, 46, 113, 70, 157, 151, 143, 121,
        149, 133, 64, 194, 106, 180, 177, 170, 179, 205, 86, 131, 205, 111, 189, 186, 130, 138,
        144, 108, 115, 195, 117, 188, 113, 160, 161, 189, 139, 46, 140, 198, 165,
    ];
    const COLOUR_OF_A_PART: [u8; 64] = [
        118, 108, 98, 143, 122, 96, 163, 131, 129, 144, 134, 153, 89, 149, 136, 172, 160, 111, 114,
        130, 124, 154, 127, 104, 136, 111, 108, 125, 154, 147, 101, 134, 156, 147, 132, 119, 149,
        141, 126, 142, 109, 104, 119, 154, 124, 142, 108, 140, 150, 129, 121, 148, 113, 126, 92,
        94, 90, 119, 109, 89, 130, 103, 97, 102,
    ];
    const LIGHT_OF_ALL_MADE_SMALLER: [u8; 128] = [
        112, 138, 149, 111, 58, 99, 149, 160, 109, 93, 108, 166, 87, 68, 102, 123, 83, 105, 141,
        139, 79, 164, 88, 140, 116, 152, 178, 98, 109, 132, 107, 136, 132, 151, 88, 130, 77, 124,
        161, 139, 148, 161, 114, 138, 104, 117, 108, 145, 83, 119, 98, 150, 103, 83, 138, 151, 147,
        128, 96, 123, 120, 155, 87, 127, 84, 101, 104, 143, 165, 150, 118, 88, 101, 148, 145, 141,
        128, 108, 76, 183, 116, 153, 134, 128, 132, 147, 170, 160, 151, 160, 85, 184, 156, 80, 116,
        132, 215, 134, 147, 157, 118, 164, 55, 143, 78, 67, 105, 78, 165, 130, 101, 119, 16, 16,
        16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    ];
    const COLOUR_OF_ALL_MADE_SMALLER: [u8; 64] = [
        135, 162, 105, 132, 130, 135, 136, 117, 137, 138, 116, 151, 135, 144, 130, 122, 145, 132,
        148, 115, 136, 144, 134, 121, 107, 116, 130, 143, 116, 143, 137, 126, 133, 135, 131, 140,
        113, 132, 103, 116, 108, 117, 121, 117, 108, 120, 154, 149, 108, 134, 112, 123, 117, 114,
        124, 117, 133, 133, 146, 133, 110, 119, 123, 120,
    ];

    fn device() -> Device {
        let instance = Instance::open().unwrap();
        let adapters = instance.adapters().unwrap();
        let able = adapters.iter().find(|adapter| adapter.can_draw()).unwrap();

        instance.device_to_draw(able).unwrap()
    }

    fn noise(length: usize) -> Vec<u8> {
        let mut state = 0x2545_f491_u32;

        (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state.to_le_bytes()[1]
            })
            .collect()
    }

    fn read_back(parter: &Parter) -> [Vec<u8>; 2] {
        let opened = &parter.opened;
        let raw = &opened.raw;

        [0, 1].map(|at| {
            let plane = &parter.planes[at];
            let length = plane.extent.width * plane.extent.height * PLANES[at].2;
            let read = Mapped::of(opened, length as usize, For::ReadingBack).unwrap();
            let whole = vk::BufferImageCopy::default()
                .image_extent(plane.extent.into())
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            let asked = [vk::CommandBufferSubmitInfo::default().command_buffer(parter.commands)];
            let asked = [vk::SubmitInfo2::default().command_buffer_infos(&asked)];

            unsafe {
                raw.device_wait_idle().unwrap();
                raw.reset_command_pool(parter.pool, vk::CommandPoolResetFlags::empty())
                    .unwrap();
                raw.begin_command_buffer(parter.commands, &vk::CommandBufferBeginInfo::default())
                    .unwrap();
                raw.cmd_copy_image_to_buffer(
                    parter.commands,
                    plane.raw,
                    vk::ImageLayout::GENERAL,
                    read.raw,
                    slice::from_ref(&whole),
                );
                raw.end_command_buffer(parter.commands).unwrap();
                raw.queue_submit2(opened.queue, &asked, vk::Fence::null())
                    .unwrap();
                raw.device_wait_idle().unwrap();
            }

            read.bytes().to_vec()
        })
    }

    fn filmed(part: Rect) -> [Vec<u8>; 2] {
        let device = device();
        let opened = &device.opened;
        let pipelines = Pipelines::new(&device).unwrap();
        let picture = Texture::in_depth(&pipelines, SCREEN, Depth::Eight, false).unwrap();
        let stride = extent_of(SCREEN).unwrap().width * 4;

        picture
            .fill(stride, |bytes| {
                bytes.copy_from_slice(&noise(bytes.len()));
                Ok(())
            })
            .unwrap();

        let coded = described(FILM)
            .format(vk::Format::G8_B8R8_2PLANE_420_UNORM)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::TRANSFER_DST);
        let coded = unsafe { opened.raw.create_image(&coded, None) }.unwrap();
        let needs = unsafe { opened.raw.get_image_memory_requirements(coded) };
        let memory = opened
            .allocated(
                needs,
                &[vk::MemoryPropertyFlags::empty()],
                vk::MemoryAllocateInfo::default(),
            )
            .unwrap();

        unsafe { opened.raw.bind_image_memory(coded, memory, 0) }.unwrap();

        let mut parter = Parter::new(opened, FILM, part_of(SCREEN, part, FILM)).unwrap();

        parter.parts(picture.image(), coded).unwrap();

        let planes = read_back(&parter);

        unsafe {
            opened.raw.destroy_image(coded, None);
            opened.raw.free_memory(memory, None);
        }

        planes
    }

    #[test]
    #[ignore = "needs a Vulkan driver"]
    fn a_film_is_parted_into_the_very_numbers_it_always_was() {
        let part = filmed(Rect::new(3, 1, 16, 8));
        let all = filmed(Rect::new(0, 0, SCREEN.width, SCREEN.height));

        assert_eq!(part, [&LIGHT_OF_A_PART[..], &COLOUR_OF_A_PART[..]]);
        assert_eq!(
            all,
            [
                &LIGHT_OF_ALL_MADE_SMALLER[..],
                &COLOUR_OF_ALL_MADE_SMALLER[..]
            ]
        );
    }
}
