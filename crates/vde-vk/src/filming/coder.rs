use std::{ptr, rc::Rc, slice};

use ash::{
    prelude::VkResult,
    vk::{self, native as std_h264},
};

use crate::{
    device::{Films, Opened},
    error::{Error, Op, Result},
    filming::{
        Change, turn,
        written::{Offered, Plan, colours_and_order, picture_set},
    },
    memory::{Image, Mapped, WHOLE, described},
};

const LAYERS_KEPT: u32 = 2;
const NV12: vk::Format = vk::Format::G8_B8R8_2PLANE_420_UNORM;
const NUMBERS: u32 = 256;

#[derive(Clone, Copy, Debug)]
struct Kept {
    layer: u32,
    number: u32,
}

struct Able {
    offered: Offered,
    header: vk::ExtensionProperties,
    aligned: usize,
    is_even: bool,
    qp: [i32; 2],
}

pub(crate) struct Coder {
    pub head: Vec<u8>,
    pub plan: Plan,
    pub picture: Image,
    before: Image,
    coded: Mapped,
    able: Able,
    session: vk::VideoSessionKHR,
    backed: Vec<vk::DeviceMemory>,
    parameters: vk::VideoSessionParametersKHR,
    told: vk::QueryPool,
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    finished: vk::Fence,
    last: Option<Kept>,
    films: u32,
    opened: Rc<Opened>,
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
struct Told {
    from: u32,
    length: u32,
    status: i32,
}

impl Able {
    fn of(opened: &Opened, films: &Films) -> Result<Self> {
        const FOR_A_KEY: i32 = 20;
        const FOR_THE_REST: i32 = 22;

        let mut of_h264 = vk::VideoEncodeH264CapabilitiesKHR::default();
        let mut of_encoding = vk::VideoEncodeCapabilitiesKHR::default();

        let mut told = vk::VideoCapabilitiesKHR::default()
            .push_next(&mut of_encoding)
            .push_next(&mut of_h264);

        with_the_profile(|profile| unsafe {
            (films.asks.fp().get_physical_device_video_capabilities_khr)(
                opened.physical,
                profile,
                &raw mut told,
            )
        })
        .result()
        .map_err(Op::AskingWhatIsFilmed.failed())?;

        let (smallest, largest, header, aligned) = (
            told.min_coded_extent,
            told.max_coded_extent,
            told.std_header_version,
            told.min_bitstream_buffer_size_alignment,
        );
        let has = |flag| of_h264.std_syntax_flags.contains(flag);
        let qp = |qp: i32| qp.clamp(of_h264.min_qp, of_h264.max_qp);

        Ok(Self {
            offered: Offered {
                smallest,
                largest,
                level: of_h264.max_level_idc,
                cuts_finer: has(vk::VideoEncodeH264StdFlagsKHR::TRANSFORM_8X8_MODE_FLAG_SET),
                packs_closer: has(vk::VideoEncodeH264StdFlagsKHR::ENTROPY_CODING_MODE_FLAG_SET),
            },
            header,
            aligned: usize::try_from(aligned).unwrap_or(1).max(1),
            is_even: of_encoding
                .rate_control_modes
                .contains(vk::VideoEncodeRateControlModeFlagsKHR::DISABLED),
            qp: [qp(FOR_A_KEY), qp(FOR_THE_REST)],
        })
    }

    fn pace(&self) -> vk::VideoEncodeRateControlInfoKHR<'static> {
        vk::VideoEncodeRateControlInfoKHR::default().rate_control_mode(if self.is_even {
            vk::VideoEncodeRateControlModeFlagsKHR::DISABLED
        } else {
            vk::VideoEncodeRateControlModeFlagsKHR::DEFAULT
        })
    }
}

impl Coder {
    pub fn new(opened: &Rc<Opened>, wanted: vk::Extent2D, at_most_a_second: u32) -> Result<Self> {
        let films = films_of(opened)?;
        let able = Able::of(opened, films)?;
        let plan = Plan::of(wanted, at_most_a_second, &able.offered).ok_or(Error::NotFilmed {
            width: wanted.width.cast_signed(),
            height: wanted.height.cast_signed(),
        })?;
        let families = [opened.family, films.family];

        let picture = with_the_profiles(|profiles| {
            let mut asked = described(plan.coded)
                .format(NV12)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(
                    vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::VIDEO_ENCODE_SRC_KHR,
                )
                .push_next(profiles);

            if opened.family != films.family {
                asked = asked
                    .sharing_mode(vk::SharingMode::CONCURRENT)
                    .queue_family_indices(&families);
            }

            Image::of_layers(opened, plan.coded, asked)
        })?;
        let before = with_the_profiles(|profiles| {
            let asked = described(plan.coded)
                .format(NV12)
                .array_layers(LAYERS_KEPT)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::VIDEO_ENCODE_DPB_KHR)
                .push_next(profiles);

            Image::of_layers(opened, plan.coded, asked)
        })?;
        let coded = with_the_profiles(|profiles| {
            const FOR_THE_HEADS: usize = 1 << 16;

            let pixels = plan.coded.width as usize * plan.coded.height as usize;
            let room = (pixels * 3 / 2 + FOR_THE_HEADS).next_multiple_of(able.aligned);
            let asked = vk::BufferCreateInfo::default()
                .usage(vk::BufferUsageFlags::VIDEO_ENCODE_DST_KHR)
                .push_next(profiles);

            Mapped::to_be_read(opened, room, asked)
        })?;

        let mut coder = Self {
            head: Vec::new(),
            plan,
            picture,
            before,
            coded,
            able,
            session: vk::VideoSessionKHR::null(),
            backed: Vec::new(),
            parameters: vk::VideoSessionParametersKHR::null(),
            told: vk::QueryPool::null(),
            pool: vk::CommandPool::null(),
            commands: vk::CommandBuffer::null(),
            finished: vk::Fence::null(),
            last: None,
            films: 0,
            opened: Rc::clone(opened),
        };

        coder.begin(films).map_err(Op::BeginningAFilm.failed())?;
        coder.back(films)?;
        coder.say(films).map_err(Op::BeginningAFilm.failed())?;
        Ok(coder)
    }

    fn begin(&mut self, films: &Films) -> VkResult<()> {
        let raw = &self.opened.raw;
        let device = raw.handle();

        with_the_profile(|profile| {
            let mut level = vk::VideoEncodeH264SessionCreateInfoKHR::default()
                .use_max_level_idc(true)
                .max_level_idc(self.able.offered.level);

            let asked = vk::VideoSessionCreateInfoKHR::default()
                .queue_family_index(films.family)
                .video_profile(profile)
                .picture_format(NV12)
                .max_coded_extent(self.plan.coded)
                .reference_picture_format(NV12)
                .max_dpb_slots(LAYERS_KEPT)
                .max_active_reference_pictures(1)
                .std_header_version(&self.able.header)
                .push_next(&mut level);

            unsafe {
                (films.codes.fp().create_video_session_khr)(
                    device,
                    &raw const asked,
                    ptr::null(),
                    &raw mut self.session,
                )
            }
            .result()
        })?;

        self.told = with_the_profile(|profile| {
            let mut profile = *profile;
            let mut feedback = vk::QueryPoolVideoEncodeFeedbackCreateInfoKHR::default()
                .encode_feedback_flags(
                    vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BUFFER_OFFSET
                        | vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BYTES_WRITTEN,
                );

            let asked = vk::QueryPoolCreateInfo::default()
                .query_type(vk::QueryType::VIDEO_ENCODE_FEEDBACK_KHR)
                .query_count(1)
                .push_next(&mut feedback)
                .push_next(&mut profile);

            unsafe { raw.create_query_pool(&asked, None) }
        })?;

        let pool = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::TRANSIENT)
            .queue_family_index(films.family);

        self.pool = unsafe { raw.create_command_pool(&pool, None) }?;

        let commands = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.pool)
            .command_buffer_count(1);

        self.commands = unsafe { raw.allocate_command_buffers(&commands) }?[0];
        self.finished = unsafe { raw.create_fence(&vk::FenceCreateInfo::default(), None) }?;
        Ok(())
    }

    fn back(&mut self, films: &Films) -> Result<()> {
        let failed = Op::BeginningAFilm;
        let device = self.opened.raw.handle();
        let functions = films.codes.fp();
        let mut count = 0;

        unsafe {
            (functions.get_video_session_memory_requirements_khr)(
                device,
                self.session,
                &raw mut count,
                ptr::null_mut(),
            )
        }
        .result()
        .map_err(failed.failed())?;

        let mut needs = vec![vk::VideoSessionMemoryRequirementsKHR::default(); count as usize];

        unsafe {
            (functions.get_video_session_memory_requirements_khr)(
                device,
                self.session,
                &raw mut count,
                needs.as_mut_ptr(),
            )
        }
        .result()
        .map_err(failed.failed())?;

        let mut bound = Vec::new();

        for needs in &needs {
            let memory = self.opened.allocated(
                needs.memory_requirements,
                &[
                    vk::MemoryPropertyFlags::DEVICE_LOCAL,
                    vk::MemoryPropertyFlags::empty(),
                ],
                vk::MemoryAllocateInfo::default(),
            )?;

            self.backed.push(memory);
            bound.push(
                vk::BindVideoSessionMemoryInfoKHR::default()
                    .memory_bind_index(needs.memory_bind_index)
                    .memory(memory)
                    .memory_size(needs.memory_requirements.size),
            );
        }

        unsafe {
            (functions.bind_video_session_memory_khr)(
                device,
                self.session,
                bound.len() as u32,
                bound.as_ptr(),
            )
        }
        .result()
        .map_err(failed.failed())
    }

    fn say(&mut self, films: &Films) -> VkResult<()> {
        let device = self.opened.raw.handle();
        let said = colours_and_order();
        let sequence = [self.plan.sequence(&self.able.offered, &said)];
        let pictures = [picture_set(&self.able.offered)];

        let both = vk::VideoEncodeH264SessionParametersAddInfoKHR::default()
            .std_sp_ss(&sequence)
            .std_pp_ss(&pictures);

        let mut of_h264 = vk::VideoEncodeH264SessionParametersCreateInfoKHR::default()
            .max_std_sps_count(1)
            .max_std_pps_count(1)
            .parameters_add_info(&both);

        let asked = vk::VideoSessionParametersCreateInfoKHR::default()
            .video_session(self.session)
            .push_next(&mut of_h264);

        unsafe {
            (films.codes.fp().create_video_session_parameters_khr)(
                device,
                &raw const asked,
                ptr::null(),
                &raw mut self.parameters,
            )
        }
        .result()?;

        let mut wanted = vk::VideoEncodeH264SessionParametersGetInfoKHR::default()
            .write_std_sps(true)
            .write_std_pps(true);

        let asked = vk::VideoEncodeSessionParametersGetInfoKHR::default()
            .video_session_parameters(self.parameters)
            .push_next(&mut wanted);
        let read = |length: &mut usize, into: *mut u8| {
            unsafe {
                (films.encodes.fp().get_encoded_video_session_parameters_khr)(
                    device,
                    &raw const asked,
                    ptr::null_mut(),
                    length,
                    into.cast(),
                )
            }
            .result()
        };
        let mut length = 0;

        read(&mut length, ptr::null_mut())?;

        let mut head = vec![0; length];

        read(&mut length, head.as_mut_ptr())?;
        head.truncate(length);
        self.head = head;
        Ok(())
    }

    pub fn encodes(&mut self, parted: vk::Semaphore, is_key: bool) -> Result<&[u8]> {
        const PATIENCE: u64 = 5_000_000_000;

        let films = films_of(&self.opened)?;
        let failed = Op::Filming;
        let before = self
            .last
            .filter(|before| !is_key && before.number + 1 < NUMBERS / 2);
        let now = Kept {
            layer: before.map_or(0, |before| (before.layer + 1) % LAYERS_KEPT),
            number: before.map_or(0, |before| before.number + 1),
        };

        self.write(films, before, now).map_err(failed.failed())?;

        let raw = &self.opened.raw;
        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(self.commands)];
        let waits = [vk::SemaphoreSubmitInfo::default()
            .semaphore(parted)
            .stage_mask(vk::PipelineStageFlags2::VIDEO_ENCODE_KHR)];

        let asked = vk::SubmitInfo2::default()
            .wait_semaphore_infos(&waits)
            .command_buffer_infos(&commands);

        unsafe {
            raw.queue_submit2(films.queue, &[asked], self.finished)
                .map_err(failed.failed())?;
            raw.wait_for_fences(&[self.finished], true, PATIENCE)
                .map_err(Op::WaitingForTheGpu.failed())?;
            raw.reset_fences(&[self.finished])
                .map_err(failed.failed())?;
        }

        let mut told = [Told::default()];

        unsafe {
            raw.get_query_pool_results(
                self.told,
                0,
                &mut told,
                vk::QueryResultFlags::WITH_STATUS_KHR | vk::QueryResultFlags::WAIT,
            )
        }
        .map_err(failed.failed())?;

        let [told] = told;
        let written = told.from as usize..told.from as usize + told.length as usize;

        self.films = self.films.wrapping_add(1);

        if told.status != vk::QueryResultStatusKHR::COMPLETE.as_raw() {
            self.last = None;
            return Err(Error::LostPicture);
        }

        self.last = Some(now);
        self.coded.bytes().get(written).ok_or(Error::LostPicture)
    }

    fn write(&self, films: &Films, before: Option<Kept>, now: Kept) -> VkResult<()> {
        let raw = &self.opened.raw;
        let is_first = self.films == 0;
        let encoding = vk::PipelineStageFlags2::VIDEO_ENCODE_KHR;
        let read_and_written =
            vk::AccessFlags2::VIDEO_ENCODE_READ_KHR | vk::AccessFlags2::VIDEO_ENCODE_WRITE_KHR;
        let family = vk::QUEUE_FAMILY_IGNORED;

        let kept = (
            vk::ImageLayout::VIDEO_ENCODE_DPB_KHR,
            encoding,
            read_and_written,
            family,
        );
        let taken = Change {
            image: self.picture.raw,
            range: WHOLE,
            from: (
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                encoding,
                vk::AccessFlags2::NONE,
                family,
            ),
            to: (
                vk::ImageLayout::VIDEO_ENCODE_SRC_KHR,
                encoding,
                vk::AccessFlags2::VIDEO_ENCODE_READ_KHR,
                family,
            ),
        };
        let remembered = Change {
            image: self.before.raw,
            range: vk::ImageSubresourceRange {
                layer_count: LAYERS_KEPT,
                ..WHOLE
            },
            from: if is_first {
                (
                    vk::ImageLayout::UNDEFINED,
                    encoding,
                    vk::AccessFlags2::NONE,
                    family,
                )
            } else {
                kept
            },
            to: kept,
        };

        unsafe {
            raw.reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty())?;
            raw.begin_command_buffer(
                self.commands,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            raw.cmd_reset_query_pool(self.commands, self.told, 0, 1);
        }

        turn(raw, self.commands, [taken, remembered]);

        let resource = |layer| {
            vk::VideoPictureResourceInfoKHR::default()
                .coded_extent(self.plan.coded)
                .base_array_layer(layer)
                .image_view_binding(self.before.view)
        };
        let [now_kept, before_kept] =
            [Some(now), before].map(|kept| resource(kept.map_or(0, |kept| kept.layer)));
        let [now_told, before_told] =
            [Some(now), before].map(|kept| reference(kept.map_or(0, |kept| kept.number)));

        let [mut now_said, mut before_said] = [&now_told, &before_told]
            .map(|told| vk::VideoEncodeH264DpbSlotInfoKHR::default().std_reference_info(told));
        let setup = vk::VideoReferenceSlotInfoKHR::default()
            .slot_index(now.layer.cast_signed())
            .picture_resource(&now_kept)
            .push_next(&mut now_said);
        let looked_at = before.map(|before| {
            vk::VideoReferenceSlotInfoKHR::default()
                .slot_index(before.layer.cast_signed())
                .picture_resource(&before_kept)
                .push_next(&mut before_said)
        });
        let references: Vec<_> = looked_at.into_iter().collect();
        let mut bound = references.clone();

        bound.push(vk::VideoReferenceSlotInfoKHR {
            slot_index: -1,
            ..setup
        });

        let mut pace = self.able.pace();
        let mut begins = vk::VideoBeginCodingInfoKHR::default()
            .video_session(self.session)
            .video_session_parameters(self.parameters)
            .reference_slots(&bound);

        if !is_first {
            begins = begins.push_next(&mut pace);
        }

        unsafe {
            (films.codes.fp().cmd_begin_video_coding_khr)(self.commands, &raw const begins);
        }

        if is_first {
            let mut pace = self.able.pace();

            let begun = vk::VideoCodingControlInfoKHR::default()
                .flags(
                    vk::VideoCodingControlFlagsKHR::RESET
                        | vk::VideoCodingControlFlagsKHR::ENCODE_RATE_CONTROL,
                )
                .push_next(&mut pace);

            unsafe {
                (films.codes.fp().cmd_control_video_coding_khr)(self.commands, &raw const begun);
            }
        }

        let lists = only(before.map(|before| before.layer));
        let picture = std_h264::StdVideoEncodeH264PictureInfo {
            flags: std_h264::StdVideoEncodeH264PictureInfoFlags {
                _bitfield_align_1: [],
                _bitfield_1: std_h264::StdVideoEncodeH264PictureInfoFlags::new_bitfield_1(
                    before.is_none().into(),
                    1,
                    0,
                    0,
                    0,
                    0,
                ),
            },
            seq_parameter_set_id: 0,
            pic_parameter_set_id: 0,
            idr_pic_id: (self.films % 2) as u16,
            primary_pic_type: kind_of(now.number),
            frame_num: now.number,
            PicOrderCnt: order_of(now.number),
            temporal_id: 0,
            reserved1: [0; 3],
            pRefLists: if before.is_some() {
                &raw const lists
            } else {
                ptr::null()
            },
        };
        let head = slice_head(before.is_none());
        let [of_a_key, of_the_rest] = self.able.qp;

        let slices = [vk::VideoEncodeH264NaluSliceInfoKHR::default()
            .constant_qp(match (self.able.is_even, before) {
                (false, _) => 0,
                (true, None) => of_a_key,
                (true, Some(_)) => of_the_rest,
            })
            .std_slice_header(&head)];

        let mut of_h264 = vk::VideoEncodeH264PictureInfoKHR::default()
            .nalu_slice_entries(&slices)
            .std_picture_info(&picture);

        let asked = vk::VideoEncodeInfoKHR::default()
            .dst_buffer(self.coded.raw)
            .dst_buffer_range((self.coded.length - self.coded.length % self.able.aligned) as u64)
            .src_picture_resource(
                vk::VideoPictureResourceInfoKHR::default()
                    .coded_extent(self.plan.coded)
                    .image_view_binding(self.picture.view),
            )
            .setup_reference_slot(&setup)
            .reference_slots(&references)
            .push_next(&mut of_h264);
        let read = [vk::MemoryBarrier2::default()
            .src_stage_mask(encoding)
            .src_access_mask(vk::AccessFlags2::VIDEO_ENCODE_WRITE_KHR)
            .dst_stage_mask(vk::PipelineStageFlags2::HOST)
            .dst_access_mask(vk::AccessFlags2::HOST_READ)];

        unsafe {
            raw.cmd_begin_query(self.commands, self.told, 0, vk::QueryControlFlags::empty());
            (films.encodes.fp().cmd_encode_video_khr)(self.commands, &raw const asked);
            raw.cmd_end_query(self.commands, self.told, 0);
            (films.codes.fp().cmd_end_video_coding_khr)(
                self.commands,
                &vk::VideoEndCodingInfoKHR::default(),
            );
            raw.cmd_pipeline_barrier2(
                self.commands,
                &vk::DependencyInfo::default().memory_barriers(&read),
            );
            raw.end_command_buffer(self.commands)
        }
    }
}

impl Drop for Coder {
    fn drop(&mut self) {
        let raw = &self.opened.raw;

        unsafe {
            let _ = raw.device_wait_idle();

            raw.destroy_fence(self.finished, None);
            raw.destroy_command_pool(self.pool, None);
            raw.destroy_query_pool(self.told, None);

            if let Some(films) = &self.opened.films {
                let functions = films.codes.fp();

                (functions.destroy_video_session_parameters_khr)(
                    raw.handle(),
                    self.parameters,
                    ptr::null(),
                );
                (functions.destroy_video_session_khr)(raw.handle(), self.session, ptr::null());
            }

            for memory in &self.backed {
                raw.free_memory(*memory, None);
            }
        }
    }
}

fn films_of(opened: &Opened) -> Result<&Films> {
    opened.films.as_ref().ok_or(Error::NotOpenedToFilm)
}

fn with_the_profile<R>(does: impl FnOnce(&vk::VideoProfileInfoKHR<'_>) -> R) -> R {
    let mut of_h264 = vk::VideoEncodeH264ProfileInfoKHR::default()
        .std_profile_idc(std_h264::StdVideoH264ProfileIdc_STD_VIDEO_H264_PROFILE_IDC_HIGH);

    let profile = vk::VideoProfileInfoKHR::default()
        .video_codec_operation(vk::VideoCodecOperationFlagsKHR::ENCODE_H264)
        .chroma_subsampling(vk::VideoChromaSubsamplingFlagsKHR::TYPE_420)
        .luma_bit_depth(vk::VideoComponentBitDepthFlagsKHR::TYPE_8)
        .chroma_bit_depth(vk::VideoComponentBitDepthFlagsKHR::TYPE_8)
        .push_next(&mut of_h264);

    does(&profile)
}

fn with_the_profiles<R>(does: impl FnOnce(&mut vk::VideoProfileListInfoKHR<'_>) -> R) -> R {
    with_the_profile(|profile| {
        does(&mut vk::VideoProfileListInfoKHR::default().profiles(slice::from_ref(profile)))
    })
}

const fn kind_of(number: u32) -> std_h264::StdVideoH264PictureType {
    if number == 0 {
        std_h264::StdVideoH264PictureType_STD_VIDEO_H264_PICTURE_TYPE_IDR
    } else {
        std_h264::StdVideoH264PictureType_STD_VIDEO_H264_PICTURE_TYPE_P
    }
}

const fn order_of(number: u32) -> i32 {
    const FIELDS_OF_A_PICTURE: u32 = 2;

    (number * FIELDS_OF_A_PICTURE).cast_signed()
}

fn reference(number: u32) -> std_h264::StdVideoEncodeH264ReferenceInfo {
    std_h264::StdVideoEncodeH264ReferenceInfo {
        flags: std_h264::StdVideoEncodeH264ReferenceInfoFlags {
            _bitfield_align_1: [],
            _bitfield_1: std_h264::StdVideoEncodeH264ReferenceInfoFlags::new_bitfield_1(0, 0),
        },
        primary_pic_type: kind_of(number),
        FrameNum: number,
        PicOrderCnt: order_of(number),
        long_term_pic_num: 0,
        long_term_frame_idx: 0,
        temporal_id: 0,
    }
}

fn only(slot: Option<u32>) -> std_h264::StdVideoEncodeH264ReferenceListsInfo {
    const NOTHING: u8 = 0xff;
    const MOST: usize = 32;

    let mut first = [NOTHING; MOST];

    if let Some(slot) = slot {
        first[0] = slot as u8;
    }

    std_h264::StdVideoEncodeH264ReferenceListsInfo {
        flags: std_h264::StdVideoEncodeH264ReferenceListsInfoFlags {
            _bitfield_align_1: [],
            _bitfield_1: std_h264::StdVideoEncodeH264ReferenceListsInfoFlags::new_bitfield_1(
                0, 0, 0,
            ),
        },
        num_ref_idx_l0_active_minus1: 0,
        num_ref_idx_l1_active_minus1: 0,
        RefPicList0: first,
        RefPicList1: [NOTHING; MOST],
        refList0ModOpCount: 0,
        refList1ModOpCount: 0,
        refPicMarkingOpCount: 0,
        reserved1: [0; 7],
        pRefList0ModOperations: ptr::null(),
        pRefList1ModOperations: ptr::null(),
        pRefPicMarkingOperations: ptr::null(),
    }
}

fn slice_head(is_key: bool) -> std_h264::StdVideoEncodeH264SliceHeader {
    std_h264::StdVideoEncodeH264SliceHeader {
        flags: std_h264::StdVideoEncodeH264SliceHeaderFlags {
            _bitfield_align_1: [],
            _bitfield_1: std_h264::StdVideoEncodeH264SliceHeaderFlags::new_bitfield_1(0, 0, 0),
        },
        first_mb_in_slice: 0,
        slice_type: if is_key {
            std_h264::StdVideoH264SliceType_STD_VIDEO_H264_SLICE_TYPE_I
        } else {
            std_h264::StdVideoH264SliceType_STD_VIDEO_H264_SLICE_TYPE_P
        },
        slice_alpha_c0_offset_div2: 0,
        slice_beta_offset_div2: 0,
        slice_qp_delta: 0,
        reserved1: 0,
        cabac_init_idc: std_h264::StdVideoH264CabacInitIdc_STD_VIDEO_H264_CABAC_INIT_IDC_0,
        disable_deblocking_filter_idc:
            std_h264::StdVideoH264DisableDeblockingFilterIdc_STD_VIDEO_H264_DISABLE_DEBLOCKING_FILTER_IDC_ENABLED,
        pWeightTable: ptr::null(),
    }
}
