use vde_core::Size;

use super::{
    Agreed, CHROMA_SITE, CORNERS, CURVE, LEFT_OPEN, MANDATORY, MATRIX, MODIFIER, PIXEL, RANGE,
    Settled, buffers, formats, told_beside,
};
use crate::{
    look::{Colours, Look, Offer, Pixel},
    pod::{Field, How, Pod},
};

const SIZE: Size = Size {
    width: 1920,
    height: 1080,
};

fn look(pixel: Pixel, colours: Colours, modifiers: &[u64], is_in_memory: bool) -> Look {
    Look {
        pixel,
        colours,
        modifiers: modifiers.to_vec(),
        is_in_memory,
    }
}

fn offer(looks: Vec<Look>) -> Offer {
    Offer {
        size: SIZE,
        looks,
        at_most_a_second: 144,
    }
}

fn every_look(modifiers: &[u64]) -> Offer {
    offer(vec![
        look(Pixel::Xrgb210, Colours::PQ, modifiers, true),
        look(Pixel::RgbaF16, Colours::LINEAR, modifiers, true),
        look(Pixel::Xrgb210, Colours::P3, modifiers, true),
        look(Pixel::Bgrx, Colours::SRGB, modifiers, true),
    ])
}

fn told(format: &Pod, key: u32) -> (u32, u32) {
    let field = format.field(key).unwrap();
    let Pod::Id(id) = field.pod else {
        panic!("{:?} is no id", field.pod);
    };

    (id, field.flags)
}

#[test]
fn looks_are_offered_best_first_and_within_each_from_the_quickest_to_the_one_all_can_read() {
    let offer = every_look(&[9, 0]);
    let settled = Settled {
        pixel: Pixel::RgbaF16,
        colours: Colours::LINEAR,
        modifier: 9,
    };

    let of = |formats: &[Pod]| {
        formats
            .iter()
            .map(|format| Agreed::of(format).unwrap())
            .map(|agreed| {
                (
                    agreed.pixel,
                    agreed.colours,
                    agreed.modifiers,
                    agreed.is_open,
                )
            })
            .collect::<Vec<_>>()
    };
    let open = |pixel, colours| (pixel, colours, vec![9, 0], true);
    let in_memory = |pixel, colours| (pixel, colours, vec![], false);

    assert_eq!(
        of(&formats(&offer, None)),
        [
            open(Pixel::Xrgb210, Colours::PQ),
            in_memory(Pixel::Xrgb210, Colours::PQ),
            open(Pixel::RgbaF16, Colours::LINEAR),
            in_memory(Pixel::RgbaF16, Colours::LINEAR),
            open(Pixel::Xrgb210, Colours::P3),
            in_memory(Pixel::Xrgb210, Colours::P3),
            open(Pixel::Bgrx, Colours::SRGB),
            in_memory(Pixel::Bgrx, Colours::SRGB),
        ]
    );
    assert_eq!(
        of(&formats(&offer, Some(settled)))[2..5],
        [
            (Pixel::RgbaF16, Colours::LINEAR, vec![9], false),
            open(Pixel::RgbaF16, Colours::LINEAR),
            in_memory(Pixel::RgbaF16, Colours::LINEAR),
        ]
    );
}

#[test]
fn a_look_without_shared_memory_is_offered_for_the_gpu_alone() {
    let offer = offer(vec![look(Pixel::Bgrx, Colours::SRGB, &[9], false)]);
    let told: Vec<_> = formats(&offer, None)
        .iter()
        .map(|format| format.field(MODIFIER).map(|field| field.flags))
        .collect();

    assert_eq!(told, [Some(MANDATORY | LEFT_OPEN)]);
}

#[test]
fn every_look_but_the_last_asks_that_its_curve_and_corners_be_named() {
    let flags: Vec<_> = formats(&every_look(&[]), None)
        .iter()
        .map(|format| {
            [CURVE, CORNERS, MATRIX, RANGE, PIXEL].map(|key| format.field(key).unwrap().flags)
        })
        .collect();
    let asked = [MANDATORY, MANDATORY, 0, 0, 0];

    assert_eq!(flags, [asked, asked, asked, [0; 5]]);
}

#[test]
fn neither_look_in_srgb_asks_that_anything_be_named() {
    let offer = offer(vec![
        look(Pixel::Bgra, Colours::SRGB, &[], true),
        look(Pixel::Bgrx, Colours::SRGB, &[], true),
    ]);
    let formats = formats(&offer, None);
    let told_of: Vec<_> = formats
        .iter()
        .map(|format| [PIXEL, CURVE, CORNERS].map(|key| told(format, key)))
        .collect();

    assert_eq!(
        told_of,
        [[(12, 0), (7, 0), (1, 0)], [(8, 0), (7, 0), (1, 0)]]
    );
    assert_eq!(Agreed::of(&formats[0]).unwrap().pixel, Pixel::Bgra);
}

#[test]
fn what_is_told_beside_pictures_has_room_for_sixteen_areas_of_damage() {
    let [_, _, damage] = told_beside();

    assert_eq!(damage.field(1).unwrap().pod, Pod::Id(3));
    assert_eq!(
        damage.field(2).unwrap().pod,
        Pod::Choice(How::Range, vec![Pod::Int(256), Pod::Int(16), Pod::Int(256)])
    );
}

#[test]
fn a_program_that_is_offered_srgb_alone_is_told_its_colours_without_asking_for_them() {
    let offer = offer(vec![look(Pixel::Bgrx, Colours::SRGB, &[], true)]);
    let [format] = formats(&offer, None).try_into().unwrap();

    assert_eq!(told(&format, CURVE), (7, 0));
    assert_eq!(told(&format, CORNERS), (1, 0));
}

#[test]
fn each_look_tells_its_pixels_corners_curve_matrix_and_range() {
    let told: Vec<_> = formats(&every_look(&[]), None)
        .iter()
        .map(|format| [PIXEL, CORNERS, CURVE, MATRIX, RANGE].map(|key| told(format, key).0))
        .collect();

    assert_eq!(
        told,
        [
            [80, 7, 14, 1, 1],
            [78, 7, 1, 1, 1],
            [80, 11, 7, 1, 1],
            [8, 1, 7, 1, 1],
        ]
    );
}

fn changed(format: &Pod, key: u32, pod: Option<Pod>) -> Pod {
    let Pod::Object { kind, id, fields } = format else {
        panic!("{format:?} is no object");
    };
    let mut fields: Vec<Field> = fields
        .iter()
        .filter(|field| field.key != key)
        .cloned()
        .collect();

    fields.extend(pod.map(|pod| Field::new(key, pod)));
    Pod::Object {
        kind: *kind,
        id: *id,
        fields,
    }
}

#[test]
fn what_was_agreed_on_is_read_from_a_format() {
    let offer = every_look(&[]);
    let pq = formats(&offer, None).swap_remove(0);
    let agreed = Agreed::of(&pq).unwrap();

    assert_eq!(
        (agreed.pixel, agreed.colours),
        (Pixel::Xrgb210, Colours::PQ)
    );
    assert_eq!(agreed.size, SIZE);
    assert_eq!(agreed.at_most_a_second, Some(144));

    let fixated = changed(
        &pq,
        CURVE,
        Some(Pod::Choice(How::One, vec![Pod::Id(14), Pod::Id(14)])),
    );

    assert_eq!(Agreed::of(&fixated).unwrap().colours, Colours::PQ);
    assert_eq!(Agreed::of(&buffers(true, SIZE, Pixel::Bgrx)), None);
}

#[test]
fn a_format_that_says_nothing_of_colours_is_the_plain_srgb_one() {
    let srgb = formats(&every_look(&[]), None).pop().unwrap();
    let silent = [CORNERS, CURVE, MATRIX, RANGE]
        .into_iter()
        .fold(srgb, |format, key| changed(&format, key, None));

    assert_eq!(Agreed::of(&silent).unwrap().colours, Colours::SRGB);
}

#[test]
fn what_is_not_known_is_refused_and_not_guessed_at() {
    let pq = formats(&every_look(&[]), None).swap_remove(0);
    let unknown = [
        changed(&pq, PIXEL, Some(Pod::Id(7))),
        changed(&pq, PIXEL, None),
        changed(&pq, CORNERS, Some(Pod::Id(3))),
        changed(&pq, CURVE, Some(Pod::Id(6))),
        changed(&pq, MATRIX, Some(Pod::Id(4))),
        changed(&pq, RANGE, Some(Pod::Id(3))),
        changed(&pq, CURVE, Some(Pod::Int(14))),
        changed(&pq, CURVE, None),
        changed(&pq, CORNERS, None),
    ];

    for format in unknown {
        assert_eq!(Agreed::of(&format), None, "{format:?}");
    }
}

#[test]
fn pixels_of_eight_bytes_make_rows_and_buffers_twice_as_long() {
    const STRIDE: u32 = 4;
    const LENGTH: u32 = 3;

    let sized = |pixel| {
        let buffers = buffers(false, SIZE, pixel);

        [STRIDE, LENGTH].map(|key| buffers.field(key).unwrap().pod.clone())
    };

    for (pixel, stride) in [
        (Pixel::Bgrx, 7680),
        (Pixel::Xrgb210, 7680),
        (Pixel::RgbaF16, 15360),
    ] {
        assert_eq!(sized(pixel), [stride, stride * 1080].map(Pod::Int));
    }

    assert_eq!(buffers(true, SIZE, Pixel::RgbaF16).field(STRIDE), None);
}

fn a_film(pixel: Pixel) -> Look {
    let colours = match pixel {
        Pixel::P010 => Colours::FILM_IN_PQ,
        _ => Colours::FILM,
    };

    look(pixel, colours, &[9, 0], false)
}

#[test]
fn a_film_tells_all_of_its_colours_and_asks_for_those_it_would_be_misread_without() {
    let offer = offer(vec![a_film(Pixel::P010), a_film(Pixel::Nv12)]);
    let told: Vec<_> = formats(&offer, None)
        .iter()
        .map(|format| {
            [PIXEL, CORNERS, CURVE, MATRIX, RANGE, CHROMA_SITE].map(|key| told(format, key))
        })
        .collect();

    assert_eq!(
        told,
        [
            [
                (62, 0),
                (7, MANDATORY),
                (14, MANDATORY),
                (6, MANDATORY),
                (2, MANDATORY),
                (2, 0)
            ],
            [
                (23, 0),
                (1, 0),
                (5, 0),
                (3, MANDATORY),
                (2, MANDATORY),
                (2, 0)
            ],
        ]
    );
}

#[test]
fn no_look_in_rgb_says_where_its_colour_lies() {
    for format in formats(&every_look(&[9]), None) {
        assert_eq!(format.field(CHROMA_SITE), None);
    }
}

#[test]
fn a_film_is_as_large_as_the_even_part_of_what_it_shows_and_rgb_as_all_of_it() {
    let odd = Offer {
        size: Size {
            width: 1921,
            height: 1081,
        },
        ..offer(vec![
            a_film(Pixel::Nv12),
            look(Pixel::Bgrx, Colours::SRGB, &[], true),
        ])
    };
    let sizes: Vec<_> = formats(&odd, None)
        .iter()
        .map(|format| Agreed::of(format).unwrap())
        .map(|agreed| (agreed.pixel, agreed.size))
        .collect();

    assert_eq!(sizes, [(Pixel::Nv12, SIZE), (Pixel::Bgrx, odd.size)]);
}

#[test]
fn a_film_is_read_back_from_the_format_it_was_offered_in() {
    for pixel in [Pixel::P010, Pixel::Nv12] {
        let look = a_film(pixel);
        let [format] = formats(&offer(vec![look.clone()]), None)
            .try_into()
            .unwrap();
        let agreed = Agreed::of(&format).unwrap();

        assert_eq!((agreed.pixel, agreed.colours), (pixel, look.colours));
        assert_eq!(agreed.modifiers, [9, 0]);
    }
}

#[test]
fn a_buffer_has_one_block_for_each_plane() {
    const BLOCKS: u32 = 2;

    for (pixel, blocks) in [
        (Pixel::Bgrx, 1),
        (Pixel::Xrgb210, 1),
        (Pixel::RgbaF16, 1),
        (Pixel::Nv12, 2),
        (Pixel::P010, 2),
    ] {
        let buffers = buffers(true, SIZE, pixel);

        assert_eq!(buffers.field(BLOCKS).unwrap().pod, Pod::Int(blocks));
    }
}
