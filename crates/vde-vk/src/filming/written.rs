use std::ptr;

use ash::vk::{self, native as std_h264};

const MACROBLOCK: u32 = 16;

#[derive(Clone, Copy)]
pub(crate) struct Plan {
    pub size: vk::Extent2D,
    pub coded: vk::Extent2D,
    pub at_most_a_second: u32,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Offered {
    pub smallest: vk::Extent2D,
    pub largest: vk::Extent2D,
    pub level: std_h264::StdVideoH264LevelIdc,
    pub cuts_finer: bool,
    pub packs_closer: bool,
}

impl Plan {
    pub fn of(wanted: vk::Extent2D, at_most_a_second: u32, offered: &Offered) -> Option<Self> {
        const EVEN: u32 = 2;

        let whole = |side: u32| side - side % MACROBLOCK;
        let (widest, tallest) = (whole(offered.largest.width), whole(offered.largest.height));

        if wanted.width == 0 || wanted.height == 0 || widest == 0 || tallest == 0 {
            return None;
        }

        let shrunk = (f64::from(widest) / f64::from(wanted.width))
            .min(f64::from(tallest) / f64::from(wanted.height))
            .min(1.0);
        let side = |side: u32| {
            let side = (f64::from(side) * shrunk) as u32;

            (side - side % EVEN).max(EVEN)
        };
        let size = vk::Extent2D {
            width: side(wanted.width),
            height: side(wanted.height),
        };

        Some(Self {
            size,
            coded: vk::Extent2D {
                width: size
                    .width
                    .max(offered.smallest.width)
                    .next_multiple_of(MACROBLOCK),
                height: size
                    .height
                    .max(offered.smallest.height)
                    .next_multiple_of(MACROBLOCK),
            },
            at_most_a_second,
        })
    }

    const fn macroblocks(&self) -> [u32; 2] {
        [
            self.coded.width / MACROBLOCK,
            self.coded.height / MACROBLOCK,
        ]
    }

    fn level(&self) -> std_h264::StdVideoH264LevelIdc {
        const LEVELS: [(u32, u32, std_h264::StdVideoH264LevelIdc); 4] = [
            (
                8_192,
                245_760,
                std_h264::StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_4_1,
            ),
            (
                8_704,
                522_240,
                std_h264::StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_4_2,
            ),
            (
                36_864,
                983_040,
                std_h264::StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_5_1,
            ),
            (
                36_864,
                2_073_600,
                std_h264::StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_5_2,
            ),
        ];

        let [across, down] = self.macroblocks();

        let of_a_picture = across * down;

        LEVELS
            .into_iter()
            .find(|(most, most_a_second, _)| {
                of_a_picture <= *most
                    && of_a_picture.saturating_mul(self.at_most_a_second) <= *most_a_second
            })
            .map_or(
                std_h264::StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_6_2,
                |(_, _, level)| level,
            )
    }

    pub fn sequence(
        &self,
        offered: &Offered,
        said: &std_h264::StdVideoH264SequenceParameterSetVui,
    ) -> std_h264::StdVideoH264SequenceParameterSet {
        const NUMBERS_OF_EIGHT_BITS: u8 = 4;
        const PIXELS_OF_A_STEP: u32 = 2;

        let [across, down] = self.macroblocks();
        let right = (self.coded.width - self.size.width) / PIXELS_OF_A_STEP;
        let bottom = (self.coded.height - self.size.height) / PIXELS_OF_A_STEP;

        let is_cut = u32::from(right > 0 || bottom > 0);

        std_h264::StdVideoH264SequenceParameterSet {
            flags: std_h264::StdVideoH264SpsFlags {
                _bitfield_align_1: [],
                _bitfield_1: std_h264::StdVideoH264SpsFlags::new_bitfield_1(
                    0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, is_cut, 0, 1,
                ),
                __bindgen_padding_0: 0,
            },
            profile_idc: std_h264::StdVideoH264ProfileIdc_STD_VIDEO_H264_PROFILE_IDC_HIGH,
            level_idc: self.level().min(offered.level),
            chroma_format_idc:
                std_h264::StdVideoH264ChromaFormatIdc_STD_VIDEO_H264_CHROMA_FORMAT_IDC_420,
            seq_parameter_set_id: 0,
            bit_depth_luma_minus8: 0,
            bit_depth_chroma_minus8: 0,
            log2_max_frame_num_minus4: NUMBERS_OF_EIGHT_BITS,
            pic_order_cnt_type: std_h264::StdVideoH264PocType_STD_VIDEO_H264_POC_TYPE_0,
            offset_for_non_ref_pic: 0,
            offset_for_top_to_bottom_field: 0,
            log2_max_pic_order_cnt_lsb_minus4: NUMBERS_OF_EIGHT_BITS,
            num_ref_frames_in_pic_order_cnt_cycle: 0,
            max_num_ref_frames: 1,
            reserved1: 0,
            pic_width_in_mbs_minus1: across - 1,
            pic_height_in_map_units_minus1: down - 1,
            frame_crop_left_offset: 0,
            frame_crop_right_offset: right,
            frame_crop_top_offset: 0,
            frame_crop_bottom_offset: bottom,
            reserved2: 0,
            pOffsetForRefFrame: ptr::null(),
            pScalingLists: ptr::null(),
            pSequenceParameterSetVui: said,
        }
    }
}

pub(crate) fn colours_and_order() -> std_h264::StdVideoH264SequenceParameterSetVui {
    const NOT_SAID: u8 = 5;
    const BT_709: u8 = 1;

    std_h264::StdVideoH264SequenceParameterSetVui {
        flags: std_h264::StdVideoH264SpsVuiFlags {
            _bitfield_align_1: [],
            _bitfield_1: std_h264::StdVideoH264SpsVuiFlags::new_bitfield_1(
                0, 0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0,
            ),
            __bindgen_padding_0: 0,
        },
        aspect_ratio_idc:
            std_h264::StdVideoH264AspectRatioIdc_STD_VIDEO_H264_ASPECT_RATIO_IDC_UNSPECIFIED,
        sar_width: 0,
        sar_height: 0,
        video_format: NOT_SAID,
        colour_primaries: BT_709,
        transfer_characteristics: BT_709,
        matrix_coefficients: BT_709,
        num_units_in_tick: 0,
        time_scale: 0,
        max_num_reorder_frames: 0,
        max_dec_frame_buffering: 1,
        chroma_sample_loc_type_top_field: 0,
        chroma_sample_loc_type_bottom_field: 0,
        reserved1: 0,
        pHrdParameters: ptr::null(),
    }
}

pub(crate) fn picture_set(offered: &Offered) -> std_h264::StdVideoH264PictureParameterSet {
    std_h264::StdVideoH264PictureParameterSet {
        flags: std_h264::StdVideoH264PpsFlags {
            _bitfield_align_1: [],
            _bitfield_1: std_h264::StdVideoH264PpsFlags::new_bitfield_1(
                offered.cuts_finer.into(),
                0,
                0,
                1,
                0,
                0,
                offered.packs_closer.into(),
                0,
            ),
            __bindgen_padding_0: [0; 3],
        },
        seq_parameter_set_id: 0,
        pic_parameter_set_id: 0,
        num_ref_idx_l0_default_active_minus1: 0,
        num_ref_idx_l1_default_active_minus1: 0,
        weighted_bipred_idc:
            std_h264::StdVideoH264WeightedBipredIdc_STD_VIDEO_H264_WEIGHTED_BIPRED_IDC_DEFAULT,
        pic_init_qp_minus26: 0,
        pic_init_qs_minus26: 0,
        chroma_qp_index_offset: 0,
        second_chroma_qp_index_offset: 0,
        pScalingLists: ptr::null(),
    }
}

#[cfg(test)]
mod tests {
    use ash::vk::{self, native as std_h264};

    use super::{Offered, Plan};

    const OFFERED: Offered = Offered {
        smallest: vk::Extent2D {
            width: 128,
            height: 128,
        },
        largest: vk::Extent2D {
            width: 4096,
            height: 2176,
        },
        level: std_h264::StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_6_2,
        cuts_finer: true,
        packs_closer: true,
    };

    fn planned(width: u32, height: u32) -> Option<([u32; 2], [u32; 2])> {
        let plan = Plan::of(vk::Extent2D { width, height }, 60, &OFFERED)?;

        Some((
            [plan.size.width, plan.size.height],
            [plan.coded.width, plan.coded.height],
        ))
    }

    #[test]
    fn a_film_is_as_large_as_what_it_shows_where_the_gpu_can() {
        assert_eq!(planned(1920, 1080), Some(([1920, 1080], [1920, 1088])));
        assert_eq!(planned(641, 361), Some(([640, 360], [640, 368])));
        assert_eq!(planned(50, 3), Some(([50, 2], [128, 128])));
        assert_eq!(planned(0, 10), None);
    }

    #[test]
    fn what_is_larger_than_the_gpu_films_is_made_smaller_in_its_shape() {
        assert_eq!(planned(5120, 1440), Some(([4096, 1152], [4096, 1152])));
        assert_eq!(planned(3840, 4352), Some(([1920, 2176], [1920, 2176])));
    }

    #[test]
    fn the_level_grows_with_the_size_and_the_pace() {
        let level = |width, height, at_most_a_second| {
            Plan::of(vk::Extent2D { width, height }, at_most_a_second, &OFFERED)
                .unwrap()
                .level()
        };

        assert_eq!(
            level(1920, 1080, 30),
            std_h264::StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_4_1
        );
        assert_eq!(
            level(1920, 1080, 60),
            std_h264::StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_4_2
        );
        assert_eq!(
            level(3840, 2160, 60),
            std_h264::StdVideoH264LevelIdc_STD_VIDEO_H264_LEVEL_IDC_5_2
        );
    }
}
